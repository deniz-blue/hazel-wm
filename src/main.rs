pub mod backend;
pub mod core;
pub mod ipc;
pub mod lua;

use crate::core::shell_window::ShellWindow;
use std::{io::IsTerminal, process::ExitCode, time::Duration};

use smithay::reexports::calloop::EventLoop;
use tracing::{error, info, debug, warn};

use crate::backend::Backend;
use crate::core::{GlobalHazel, Hazel, HazelEventLoop, processes::{PublishedSessionEnvironment, set_child_environment_defaults}};
use crate::lua::typedefs::lua_typedefs;

const LOOP_INTERVAL: Duration = Duration::from_millis(20);
const CHILD_EXIT_GRACE: Duration = Duration::from_millis(500);

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("eval") => {
            exit_when_stdout_closes();
            return ipc::client::eval(args.get(2).cloned());
        }
        Some("repl") => {
            exit_when_stdout_closes();
            return ipc::client::repl();
        }
        _ => {}
    }
    if args.iter().any(|arg| arg == "--dump-typedefs") {
        exit_when_stdout_closes();
        print!("{}", lua_typedefs());
        return ExitCode::SUCCESS;
    }

    init_logging();

    info!("Starting Hazel...");
    if let Err(e) = run() {
        error!("{e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    info!("Initializing event loop...");

    let mut event_loop: HazelEventLoop =
        EventLoop::try_new().map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;

    info!("Before Hazel::new()...");
    let mut state = Hazel::new(&mut event_loop)?;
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

fn init_logging() {
    let colored = std::io::stderr().is_terminal();
    if let Ok(env_filter) = tracing_subscriber::EnvFilter::try_from_default_env() {
        tracing_subscriber::fmt().with_env_filter(env_filter).with_ansi(colored).init();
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
