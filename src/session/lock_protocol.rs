use smithay::{
    output::Output,
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        wayland_protocols::ext::session_lock::v1::server::ext_session_lock_v1::ExtSessionLockV1,
        wayland_server::protocol::{wl_output::WlOutput, wl_surface::WlSurface},
    },
    utils::SERIAL_COUNTER,
    wayland::session_lock::{LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker},
};

use tracing::error;

use crate::{
    compositor::Hazel,
    output::unplugging::is_output_unplugged,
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
        self.cancel_all_touches();
        self.focus_lock_surface();
        self.stop_waiting_for_lock_surfaces_later();
        self.confirm_lock_when_covered();
    }

    fn unlock(&mut self) {
        self.compositor.session_lock.release();
        self.after_unlocking();
    }

    fn lock_destroyed(&mut self, lock: &ExtSessionLockV1) {
        let session_lock = &mut self.compositor.session_lock;
        if session_lock.abandon(lock) && !session_lock.is_active() {
            self.after_unlocking();
        }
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
    fn after_unlocking(&mut self) {
        self.clear_keyboard_focus_of_every_seat();
        self.emit_session_event("session_unlocked");
    }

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
        self.compositor.space.outputs().filter(|output| !is_output_unplugged(output)).all(|output| {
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
    use std::{thread, time::Duration};

    use wayland_client::protocol::{wl_compositor::WlCompositor, wl_output::WlOutput, wl_surface::WlSurface};
    use wayland_protocols::ext::session_lock::v1::client::{
        ext_session_lock_manager_v1::ExtSessionLockManagerV1, ext_session_lock_surface_v1::ExtSessionLockSurfaceV1, ext_session_lock_v1::ExtSessionLockV1,
    };

    use crate::{
        compositor::headless_session::{HeadlessHazel, Recorded, TestConnection},
        surface::shown_on_output::ShownOnOutput,
    };

    fn lock(client: &mut TestConnection) -> ExtSessionLockV1 {
        let manager: ExtSessionLockManagerV1 = client.bind();
        manager.lock(&client.handle(), Recorded)
    }

    fn server_with_an_output() -> HeadlessHazel {
        let mut server = HeadlessHazel::start();
        server.add_output("A", 800, 600);
        server
    }

    fn cover_the_output(server: &mut HeadlessHazel, client: &mut TestConnection, lock: &ExtSessionLockV1) -> (WlSurface, ExtSessionLockSurfaceV1) {
        let compositor: WlCompositor = client.bind();
        let output: WlOutput = client.bind();
        let surface = compositor.create_surface(&client.handle(), Recorded);
        let lock_surface = lock.get_lock_surface(&surface, &output, &client.handle(), Recorded);
        client.roundtrip(server).unwrap();
        lock_surface.ack_configure(client.latest_serial("ext_session_lock_surface_v1.Configure"));
        client.attach_and_commit(server, &surface, (800, 600));
        (surface, lock_surface)
    }

    fn unplug_the_output(server: &mut HeadlessHazel) {
        server
            .execute(|hazel| {
                let output = hazel.compositor.virtual_outputs().remove(0);
                hazel.remove_virtual_output(&output)
            })
            .unwrap();
    }

    fn phase(server: &HeadlessHazel) -> &'static str {
        server.hazel.compositor.session_lock.phase_name()
    }

    fn shows_a_window(server: &HeadlessHazel) -> bool {
        let compositor = &server.hazel.compositor;
        let mut shown = false;
        for output in compositor.space.outputs() {
            compositor.for_each_shown_on(output, |what| shown |= matches!(what, ShownOnOutput::Window(_)));
        }
        shown
    }

    fn count_unlocks(server: &mut HeadlessHazel) {
        server.execute(|hazel| hazel.lua.lua.load("unlocks = 0 wm:on('session_unlocked', function() unlocks = unlocks + 1 end)").exec()).unwrap();
    }

    fn unlocks(server: &HeadlessHazel) -> u32 {
        server.hazel.lua.lua.globals().get("unlocks").unwrap()
    }

    fn assert_refused(server: &mut HeadlessHazel) {
        let mut intruder = server.connect();
        lock(&mut intruder);
        intruder.roundtrip(server).unwrap();
        assert!(intruder.has_received("ext_session_lock_v1.Finished"), "{:?}", intruder.client.received);
        assert!(!intruder.has_received("ext_session_lock_v1.Locked"), "{:?}", intruder.client.received);
        assert_eq!(phase(server), "locked");
    }

    #[test]
    fn a_locker_left_without_a_surface_by_an_unplugged_output_cannot_be_replaced() {
        let mut server = server_with_an_output();
        let mut locker = server.connect();
        let session_lock = lock(&mut locker);
        let (surface, lock_surface) = cover_the_output(&mut server, &mut locker, &session_lock);
        assert!(locker.has_received("ext_session_lock_v1.Locked"));

        unplug_the_output(&mut server);
        lock_surface.destroy();
        surface.destroy();
        locker.roundtrip(&mut server).unwrap();
        assert_refused(&mut server);

        session_lock.unlock_and_destroy();
        locker.roundtrip(&mut server).unwrap();
        assert_eq!(phase(&server), "unlocked");
    }

    #[test]
    fn a_locker_confirmed_without_a_surface_cannot_be_replaced() {
        let mut server = server_with_an_output();
        let mut locker = server.connect();
        lock(&mut locker);
        locker.roundtrip(&mut server).unwrap();
        thread::sleep(Duration::from_millis(1500));
        locker.roundtrip(&mut server).unwrap();
        assert!(locker.has_received("ext_session_lock_v1.Locked"));

        assert_refused(&mut server);
    }

    #[test]
    fn a_locker_that_dies_can_be_replaced_while_the_session_stays_locked() {
        let mut server = server_with_an_output();
        server.execute(|hazel| hazel.lua.lua.load("unlocks = 0 wm:on('session_unlocked', function() unlocks = unlocks + 1 end)").exec()).unwrap();
        let mut application = server.connect();
        application.map_window(&mut server, (200, 150));
        assert!(shows_a_window(&server));

        let mut first = server.connect();
        let session_lock = lock(&mut first);
        cover_the_output(&mut server, &mut first, &session_lock);
        server.disconnect(first);
        assert_eq!(phase(&server), "locked");
        assert!(!shows_a_window(&server));

        let mut second = server.connect();
        let session_lock = lock(&mut second);
        second.roundtrip(&mut server).unwrap();
        assert!(!second.has_received("ext_session_lock_v1.Finished"));
        assert_ne!(phase(&server), "unlocked");
        assert!(!shows_a_window(&server));

        cover_the_output(&mut server, &mut second, &session_lock);
        assert!(second.has_received("ext_session_lock_v1.Locked"));
        assert_eq!(phase(&server), "locked");
        assert!(!shows_a_window(&server));
        assert_eq!(server.hazel.lua.lua.globals().get::<u32>("unlocks").unwrap(), 0);
    }

    #[test]
    fn a_lock_client_that_dies_before_the_lock_is_confirmed_can_be_replaced() {
        let mut server = server_with_an_output();
        let mut first = server.connect();
        lock(&mut first);
        first.roundtrip(&mut server).unwrap();
        server.disconnect(first);

        let mut second = server.connect();
        lock(&mut second);
        second.roundtrip(&mut server).unwrap();
        assert!(!second.has_received("ext_session_lock_v1.Finished"));
        assert_eq!(server.hazel.compositor.session_lock.phase_name(), "locking");
    }

    #[test]
    fn a_lock_given_up_before_it_is_confirmed_unlocks_the_session() {
        let mut server = server_with_an_output();
        count_unlocks(&mut server);
        let mut application = server.connect();
        application.map_window(&mut server, (200, 150));
        let mut client = server.connect();
        let session_lock = lock(&mut client);
        client.roundtrip(&mut server).unwrap();
        assert!(!shows_a_window(&server));

        session_lock.destroy();
        client.roundtrip(&mut server).unwrap();
        assert_eq!(phase(&server), "unlocked");
        assert!(shows_a_window(&server));
        assert_eq!(unlocks(&server), 1);
    }

    #[test]
    fn a_replacement_that_gives_up_leaves_a_dead_lockers_session_locked() {
        let mut server = server_with_an_output();
        count_unlocks(&mut server);
        let mut application = server.connect();
        application.map_window(&mut server, (200, 150));
        let mut first = server.connect();
        let session_lock = lock(&mut first);
        cover_the_output(&mut server, &mut first, &session_lock);
        server.disconnect(first);

        let mut second = server.connect();
        lock(&mut second).destroy();
        second.roundtrip(&mut server).unwrap();
        assert_eq!(phase(&server), "locked");
        assert!(!shows_a_window(&server));
        assert_eq!(unlocks(&server), 0);

        let mut third = server.connect();
        let session_lock = lock(&mut third);
        cover_the_output(&mut server, &mut third, &session_lock);
        assert!(third.has_received("ext_session_lock_v1.Locked"));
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
    fn an_output_whose_screen_is_gone_does_not_hold_up_the_lock() {
        let mut server = server_with_an_output();
        let second = server.add_output("second", 640, 480);
        let mut application = server.connect();
        application.map_window(&mut server, (200, 150));
        let mut locker = server.connect();
        let session_lock = lock(&mut locker);
        cover_the_output(&mut server, &mut locker, &session_lock);
        assert!(!locker.has_received("ext_session_lock_v1.Locked"));

        server.execute(|hazel| hazel.unplug_output(&second, std::time::Instant::now()));
        locker.roundtrip(&mut server).unwrap();
        assert!(locker.has_received("ext_session_lock_v1.Locked"));

        server.execute(|hazel| hazel.plug_in_output(&second, std::time::Instant::now()));
        assert!(!shows_a_window(&server));
    }

    #[test]
    fn lua_hears_of_a_lock_confirmed_by_the_wait() {
        let mut server = server_with_an_output();
        server.execute(|hazel| hazel.lua.lua.load("locks = 0 wm:on('session_locked', function() locks = locks + #wm.outputs end)").exec()).unwrap();
        let mut client = server.connect();
        lock(&mut client);
        client.roundtrip(&mut server).unwrap();

        std::thread::sleep(std::time::Duration::from_millis(1500));
        client.roundtrip(&mut server).unwrap();

        assert_eq!(server.hazel.lua.lua.globals().get::<u32>("locks").unwrap(), 1);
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
