pub mod backend;
pub mod cli;
pub mod core;
pub mod ipc;
pub mod lua;

use crate::core::shell_window::ShellWindow;
use std::{io::IsTerminal, path::PathBuf, process::ExitCode, time::Duration};

use clap::Parser;

use smithay::reexports::calloop::EventLoop;
use tracing::{error, info, debug, warn};

use crate::backend::{Backend, BackendKind};
use crate::cli::{Cli, Command, RunOptions};
use crate::lua::runtime::search_compositor_dir;
use crate::core::{GlobalHazel, Hazel, HazelEventLoop, processes::{PublishedSessionEnvironment, set_child_environment_defaults}};
use crate::lua::typedefs::lua_typedefs;

const LOOP_INTERVAL: Duration = Duration::from_millis(20);
const CHILD_EXIT_GRACE: Duration = Duration::from_millis(500);

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Run(options) => start_compositor(&options, CompositorLog::Terminal),
        Command::Session(options) => start_compositor(&options, CompositorLog::SessionFile),
        Command::Eval { display, chunk } => {
            exit_when_stdout_closes();
            ipc::client::eval(display.name.as_deref(), chunk)
        }
        Command::Repl { display } => {
            exit_when_stdout_closes();
            ipc::client::repl(display.name.as_deref())
        }
        Command::Reload { display } => ipc::client::run_chunk(display.name.as_deref(), "wm:reload()"),
        Command::Errors { display } => {
            exit_when_stdout_closes();
            ipc::client::print_lua_errors(display.name.as_deref())
        }
        Command::Quit { display } => ipc::client::run_chunk(display.name.as_deref(), "wm:quit()"),
        Command::Config => {
            exit_when_stdout_closes();
            print_compositor_dir_search()
        }
        Command::Typedefs => {
            exit_when_stdout_closes();
            print!("{}", lua_typedefs());
            ExitCode::SUCCESS
        }
    }
}

#[derive(Clone, Copy)]
enum CompositorLog {
    Terminal,
    SessionFile,
}

fn start_compositor(options: &RunOptions, log: CompositorLog) -> ExitCode {
    if let Some(dir) = &options.config {
        let dir = match std::path::absolute(dir) {
            Ok(dir) => dir,
            Err(e) => {
                eprintln!("hazel: cannot use --config {}: {e}", dir.display());
                return ExitCode::FAILURE;
            }
        };
        // Safety: no other threads exist yet
        unsafe { std::env::set_var("HAZEL_COMPOSITOR_DIR", dir) };
    }
    let backend_kind = options.backend.unwrap_or_else(BackendKind::for_environment);
    match log {
        CompositorLog::Terminal => init_logging(None),
        CompositorLog::SessionFile => {
            if let Err(e) = send_output_to_session_log() {
                eprintln!("hazel: {e}");
                return ExitCode::FAILURE;
            }
            init_logging(Some("warn"));
        }
    }

    info!("Starting Hazel...");
    if let Err(e) = run(backend_kind) {
        error!("{e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn session_log_dir() -> Result<PathBuf, String> {
    let state_home = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).filter(|dir| dir.is_absolute());
    let state_home = state_home
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))
        .ok_or("neither XDG_STATE_HOME nor HOME is set, so there is nowhere to put hazel.log")?;
    Ok(state_home.join("hazel"))
}

fn send_output_to_session_log() -> Result<(), String> {
    let dir = session_log_dir()?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let log_path = dir.join("hazel.log");
    if log_path.exists() {
        let old_path = dir.join("hazel.log.old");
        std::fs::rename(&log_path, &old_path).map_err(|e| format!("cannot move {} to {}: {e}", log_path.display(), old_path.display()))?;
    }
    let log = std::fs::File::create(&log_path).map_err(|e| format!("cannot create {}: {e}", log_path.display()))?;
    rustix::stdio::dup2_stdout(&log).map_err(|e| format!("cannot send output to {}: {e}", log_path.display()))?;
    rustix::stdio::dup2_stderr(&log).map_err(|e| format!("cannot send output to {}: {e}", log_path.display()))?;
    Ok(())
}

fn print_compositor_dir_search() -> ExitCode {
    let search = search_compositor_dir();
    let loads = match &search.found {
        Ok(dir) => {
            let main = dir.join("main.lua");
            println!("{}", main.display());
            let exists = main.is_file();
            if !exists {
                eprintln!("{} does not exist, so Hazel would fail to start", main.display());
            }
            exists
        }
        Err(error) => {
            eprintln!("{error}");
            false
        }
    };
    if !search.looked_in.is_empty() {
        println!("\nLooked in, in order:");
    }
    for dir in &search.looked_in {
        let has_main = if dir.join("main.lua").is_file() { "main.lua" } else { "no main.lua" };
        println!("  {}  ({has_main})", dir.display());
    }
    if loads { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn run(backend_kind: BackendKind) -> Result<(), Box<dyn std::error::Error>> {
    info!("Initializing event loop...");

    let mut event_loop: HazelEventLoop =
        EventLoop::try_new().map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;

    info!("Before Hazel::new()...");
    let mut state = Hazel::new(&mut event_loop, backend_kind)?;
    info!("After Hazel::new()...");

    // Safety: single threaded
    unsafe { std::env::set_var("WAYLAND_DISPLAY", &state.compositor.socket_name) };
    debug!("WAYLAND_DISPLAY set to {}", state.compositor.socket_name.display());
    set_child_environment_defaults();

    let _chunk_socket = match ipc::socket_path_from_environment() {
        Ok(path) => ipc::server::listen(&event_loop.handle(), &path).map_err(|e| warn!("No Lua chunk socket: {e}")).ok(),
        Err(e) => {
            warn!("No Lua chunk socket: {e}");
            None
        }
    };

    let session_environment = matches!(state.backend, Backend::Udev(_))
        .then(|| PublishedSessionEnvironment::publish(&state.compositor.socket_name));

    GlobalHazel::execute(&mut state, core::Hazel::load_lua);

    info!("Starting event loop...");

    event_loop
        .run(Some(LOOP_INTERVAL), &mut state, move |hazel| {
            GlobalHazel::execute(hazel, |hazel| {
                hazel.emit_pending_focus_changes();
                hazel.emit_pending_cursor_shape_changes();
                let _ = hazel.wm().events.emit("tick", ());
                hazel.run_scheduled_work();
            });

            hazel.compositor.restack();
            hazel.sync_foreign_toplevels();
            hazel.sync_output_management();
            hazel.sync_output_power();
            hazel.sync_foreign_toplevel_list();
            hazel.compositor.space.refresh();
            hazel.compositor.smithay.popups.cleanup();
            let _ = hazel.display_handle.flush_clients();

            hazel.compositor.send_animated_client_sizes();
            hazel.compositor.drop_settled_closing_windows();
            for window in hazel.compositor.all_windows() {
                window.send_pending_configure();
            }
        })
        .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;

    info!("Event loop exited, shutting down...");
    if let Some(published) = session_environment {
        published.withdraw();
    }
    state.processes.terminate_all(CHILD_EXIT_GRACE);

    Ok(())
}

fn init_logging(default_filter: Option<&str>) {
    let colored = std::io::stderr().is_terminal();
    if let Ok(env_filter) = tracing_subscriber::EnvFilter::try_from_default_env() {
        tracing_subscriber::fmt().with_env_filter(env_filter).with_ansi(colored).init();
    } else if let Some(filter) = default_filter {
        tracing_subscriber::fmt().pretty().with_env_filter(tracing_subscriber::EnvFilter::new(filter)).with_ansi(colored).init();
    } else {
        tracing_subscriber::fmt().pretty().with_ansi(colored).init();
    }
}

// Rust ignores SIGPIPE at startup, so a write to a closed pipe panics instead of ending the process.
fn exit_when_stdout_closes() {
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
}
