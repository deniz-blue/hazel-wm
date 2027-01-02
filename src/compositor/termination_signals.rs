use std::{
    io,
    os::unix::net::UnixStream,
    sync::{Arc, atomic::AtomicBool},
};

use signal_hook::{
    consts::{SIGINT, SIGTERM},
    flag,
    low_level::{pipe, signal_name},
};
use smithay::reexports::calloop::{Interest, LoopHandle, Mode, PostAction, generic::Generic};
use tracing::warn;

use crate::compositor::Hazel;

pub fn quit_on_termination_signals(loop_handle: &LoopHandle<'static, Hazel>) -> io::Result<()> {
    let is_already_quitting = Arc::new(AtomicBool::new(false));
    for signal in [SIGTERM, SIGINT] {
        let (received, sent) = UnixStream::pair()?;
        // A second signal takes its default action, so that a Hazel stuck on the way out can still be killed.
        flag::register_conditional_default(signal, Arc::clone(&is_already_quitting))?;
        flag::register(signal, Arc::clone(&is_already_quitting))?;
        pipe::register(signal, sent)?;
        let name = signal_name(signal).unwrap_or("a signal");
        loop_handle
            .insert_source(Generic::new(received, Interest::READ, Mode::Level), move |_, _, hazel: &mut Hazel| {
                warn!("Quitting on {name}");
                hazel.loop_signal.stop();
                Ok(PostAction::Remove)
            })
            .map_err(|e| e.error)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use signal_hook::{consts::SIGTERM, low_level::raise};

    use crate::compositor::headless_session::HeadlessHazel;

    // Only one test may raise a signal: a second one would take the default action and end the test run.
    #[test]
    fn sigterm_ends_the_event_loop_instead_of_the_process() {
        let mut server = HeadlessHazel::start();
        server.quit_on_termination_signals();

        raise(SIGTERM).unwrap();

        assert!(server.run_until_quit(Duration::from_secs(5)));
    }
}
