pub mod animation;
pub mod backend;
pub mod capture;
pub mod cli;
pub mod clipboard;
pub mod compositor;
pub mod drawing;
mod fd_transfer;
pub mod geometry;
pub mod input;
pub mod ipc;
pub mod keyboard;
pub mod layers;
mod locking;
pub mod lua;
pub mod output;
pub mod pointer;
pub mod processes;
pub mod render;
pub mod session;
pub mod stall_log;
pub mod surface;
pub mod touch;
pub mod window;

use std::{io::IsTerminal, path::PathBuf, process::ExitCode, time::Duration};

use clap::Parser;
use smithay::reexports::calloop::EventLoop;
use tracing::{debug, error, info, warn};

use crate::{
    backend::BackendKind,
    cli::{Cli, Command, RunOptions},
    compositor::{GlobalHazel, Hazel, HazelEventLoop, event_loop::LONGEST_WAIT_FOR_EVENTS, termination_signals::quit_on_termination_signals},
    lua::{
        compositor_dir::{search_compositor_dir, user_data_dir},
        typedefs::{file::write_if_different, lua_typedefs},
    },
    processes::set_child_environment_defaults,
    session::environment::PublishedSessionEnvironment,
};

const CHILD_EXIT_GRACE: Duration = Duration::from_millis(500);

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Run(options) => start_compositor(&options, StartCommand::Run),
        Command::Session(options) => start_compositor(&options, StartCommand::Session),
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
enum StartCommand {
    Run,
    Session,
}

impl StartCommand {
    const fn publishes_session_environment(self, backend: BackendKind) -> bool {
        matches!((self, backend), (Self::Session, BackendKind::Tty))
    }
}

fn start_compositor(options: &RunOptions, start_command: StartCommand) -> ExitCode {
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
    match start_command {
        StartCommand::Run => init_logging(None),
        StartCommand::Session => {
            if let Err(e) = send_output_to_session_log() {
                eprintln!("hazel: {e}");
                return ExitCode::FAILURE;
            }
            init_logging(Some("warn"));
        }
    }

    info!("Starting Hazel...");
    if let Err(e) = run(start_command, backend_kind) {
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

fn run(start_command: StartCommand, backend_kind: BackendKind) -> Result<(), Box<dyn std::error::Error>> {
    info!("Initializing event loop...");

    let mut event_loop: HazelEventLoop = EventLoop::try_new().map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
    quit_on_termination_signals(&event_loop.handle())?;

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

    let session_environment = start_command
        .publishes_session_environment(backend_kind)
        .then(|| PublishedSessionEnvironment::publish(&state.compositor.socket_name, &mut state.processes));

    write_typedefs_for_editors();
    GlobalHazel::execute(&mut state, compositor::Hazel::load_lua);

    info!("Starting event loop...");

    GlobalHazel::execute(&mut state, |state| event_loop.run(Some(LONGEST_WAIT_FOR_EVENTS), state, compositor::Hazel::finish_event_loop_turn))
        .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;

    info!("Event loop exited, shutting down...");
    if let Some(published) = session_environment {
        published.withdraw(&state.processes);
    }
    state.processes.terminate_all(CHILD_EXIT_GRACE);

    Ok(())
}

fn write_typedefs_for_editors() {
    let Some(dir) = user_data_dir() else {
        warn!("Not writing types.lua: neither XDG_DATA_HOME nor HOME is set");
        return;
    };
    let path = dir.join("types.lua");
    if let Err(e) = write_if_different(&path, &lua_typedefs()) {
        warn!("Cannot write {}: {e}", path.display());
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_session_on_a_tty_publishes_the_session_environment() {
        assert!(StartCommand::Session.publishes_session_environment(BackendKind::Tty));
        assert!(!StartCommand::Session.publishes_session_environment(BackendKind::Nested));
        assert!(!StartCommand::Run.publishes_session_environment(BackendKind::Tty));
        assert!(!StartCommand::Run.publishes_session_environment(BackendKind::Nested));
    }
}
