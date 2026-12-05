use smithay::{
    output::Output,
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        wayland_server::protocol::{wl_output::WlOutput, wl_surface::WlSurface},
    },
    utils::SERIAL_COUNTER,
    wayland::session_lock::{LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker},
};

use tracing::error;

use crate::{
    compositor::Hazel,
    session::lock::LOCK_SURFACE_WAIT,
    stall_log::{self, Wakeup},
};

impl SessionLockHandler for Hazel {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        &mut self.compositor.protocols.session_lock_state
    }

    fn lock(&mut self, locker: SessionLocker) {
        let session_lock = &mut self.compositor.session_lock;
        if session_lock.is_active() && !session_lock.is_orphaned() {
            return;
        }
        session_lock.begin(locker);
        self.focus_lock_surface();
        self.stop_waiting_for_lock_surfaces_later();
        self.confirm_lock_when_covered();
    }

    fn unlock(&mut self) {
        self.compositor.session_lock.release();
        self.clear_keyboard_focus_of_every_seat();
        self.emit_session_event("session_unlocked");
    }

    fn new_surface(&mut self, surface: LockSurface, wl_output: WlOutput) {
        let Some(output) = Output::from_resource(&wl_output) else {
            return;
        };
        let size = self.compositor.space.output_geometry(&output).map(|geometry| geometry.size);
        self.compositor.session_lock.add_surface(surface, output, size);
        self.focus_lock_surface();
    }
}

impl Hazel {
    fn emit_session_event(&mut self, name: &str) {
        let _ = self.wm().events.emit(name, ());
    }

    pub fn lock_surface_committed(&mut self, surface: &WlSurface) {
        if self.compositor.session_lock.owns_surface(surface) {
            self.focus_lock_surface();
            self.confirm_lock_when_covered();
        }
    }

    pub fn confirm_lock_when_covered(&mut self) {
        let session_lock = &self.compositor.session_lock;
        if !session_lock.is_waiting_for_surfaces() || !(session_lock.has_waited_long_enough_for_surfaces() || self.every_output_shows_a_lock_surface()) {
            return;
        }
        if self.compositor.session_lock.confirm() {
            self.emit_session_event("session_locked");
        }
    }

    fn stop_waiting_for_lock_surfaces_later(&mut self) {
        let timer = Timer::from_duration(LOCK_SURFACE_WAIT);
        let inserted = self.compositor.loop_handle.insert_source(timer, |due, (), hazel| {
            stall_log::warn_if_late(Wakeup::SessionLockTimer, due.elapsed());
            hazel.confirm_lock_when_covered();
            TimeoutAction::Drop
        });
        if let Err(e) = inserted {
            error!("The session lock will wait for a surface on every output: {e}");
        }
    }

    fn every_output_shows_a_lock_surface(&self) -> bool {
        self.compositor.space.outputs().all(|output| {
            self.compositor.session_lock.surface_on(output).is_some_and(|surface| {
                smithay::backend::renderer::utils::with_renderer_surface_state(surface.wl_surface(), |state| state.buffer().is_some()).unwrap_or_default()
            })
        })
    }

    fn focus_lock_surface(&mut self) {
        let Some(surface) = self.compositor.session_lock.focus_surface() else {
            return;
        };
        let seats: Vec<_> = self.compositor.seats.values().cloned().collect();
        for seat in seats {
            if let Some(keyboard) = seat.get_keyboard() {
                keyboard.set_focus(self, Some(surface.clone()), SERIAL_COUNTER.next_serial());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use wayland_client::protocol::{wl_compositor::WlCompositor, wl_output::WlOutput};
    use wayland_protocols::ext::session_lock::v1::client::{ext_session_lock_manager_v1::ExtSessionLockManagerV1, ext_session_lock_v1::ExtSessionLockV1};

    use crate::compositor::headless_session::{HeadlessHazel, Recorded, TestConnection};

    fn lock(client: &mut TestConnection) -> ExtSessionLockV1 {
        let manager: ExtSessionLockManagerV1 = client.bind();
        manager.lock(&client.handle(), Recorded)
    }

    fn server_with_an_output() -> HeadlessHazel {
        let mut server = HeadlessHazel::start();
        server.add_output("A", 800, 600);
        server
    }

    #[test]
    fn a_lock_client_that_dies_before_the_lock_is_confirmed_can_be_replaced() {
        let mut server = server_with_an_output();
        let mut first = server.connect();
        lock(&mut first);
        first.roundtrip(&mut server).unwrap();
        drop(first);
        server.turn();

        let mut second = server.connect();
        lock(&mut second);
        second.roundtrip(&mut server).unwrap();
        assert!(!second.has_received("ext_session_lock_v1.Finished"));
        assert_eq!(server.hazel.compositor.session_lock.phase_name(), "locking");
    }

    #[test]
    fn a_lock_given_up_before_it_is_confirmed_can_be_asked_for_again() {
        let mut server = server_with_an_output();
        let mut client = server.connect();
        lock(&mut client).destroy();
        lock(&mut client);
        client.roundtrip(&mut server).unwrap();
        assert!(!client.has_received("ext_session_lock_v1.Finished"));
    }

    #[test]
    fn a_lock_that_leaves_an_output_without_a_surface_is_confirmed_after_a_wait() {
        let mut server = server_with_an_output();
        let mut client = server.connect();
        lock(&mut client);
        client.roundtrip(&mut server).unwrap();
        assert!(!client.has_received("ext_session_lock_v1.Locked"));

        std::thread::sleep(std::time::Duration::from_millis(1500));
        client.roundtrip(&mut server).unwrap();
        assert!(client.has_received("ext_session_lock_v1.Locked"));
    }

    #[test]
    fn removing_the_output_still_waiting_for_a_lock_surface_confirms_the_lock() {
        let mut server = server_with_an_output();
        let mut client = server.connect();
        lock(&mut client);
        client.roundtrip(&mut server).unwrap();
        assert!(!client.has_received("ext_session_lock_v1.Locked"));

        server
            .execute(|hazel| {
                let output = hazel.compositor.virtual_outputs().remove(0);
                hazel.remove_virtual_output(&output)
            })
            .unwrap();
        client.roundtrip(&mut server).unwrap();
        assert!(client.has_received("ext_session_lock_v1.Locked"));
    }

    #[test]
    fn a_lock_surface_is_resized_with_its_output() {
        let mut server = server_with_an_output();
        let mut client = server.connect();
        let compositor: WlCompositor = client.bind();
        let output: WlOutput = client.bind();
        let surface = compositor.create_surface(&client.handle(), Recorded);
        lock(&mut client).get_lock_surface(&surface, &output, &client.handle(), Recorded);
        client.roundtrip(&mut server).unwrap();
        assert!(client.has_received("width: 800, height: 600"));

        server.execute(|hazel| {
            let output = hazel.compositor.virtual_outputs().remove(0);
            hazel.set_output_scale(&output, 2.0);
        });
        client.roundtrip(&mut server).unwrap();
        assert!(client.has_received("ext_session_lock_surface_v1.Configure") && client.has_received("width: 400, height: 300"));
    }
}
