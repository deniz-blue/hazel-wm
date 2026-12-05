use smithay::{
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    wayland::{
        idle_inhibit::IdleInhibitHandler,
        idle_notify::{IdleNotifierHandler, IdleNotifierState},
    },
};

use crate::compositor::Hazel;

impl IdleNotifierHandler for Hazel {
    fn idle_notifier_state(&mut self) -> &mut IdleNotifierState<Self> {
        &mut self.compositor.protocols.idle_notifier_state
    }
}

impl IdleInhibitHandler for Hazel {
    fn inhibit(&mut self, surface: WlSurface) {
        self.compositor.idle_inhibitors.push(surface);
        self.update_idle_inhibition();
    }

    fn uninhibit(&mut self, surface: WlSurface) {
        if let Some(index) = self.compositor.idle_inhibitors.iter().position(|inhibiting| inhibiting == &surface) {
            self.compositor.idle_inhibitors.swap_remove(index);
        }
        self.update_idle_inhibition();
    }
}

impl Hazel {
    pub fn forget_idle_inhibitors_of(&mut self, surface: &WlSurface) {
        self.compositor.idle_inhibitors.retain(|inhibiting| inhibiting != surface);
        self.update_idle_inhibition();
    }

    fn update_idle_inhibition(&mut self) {
        let inhibited = !self.compositor.idle_inhibitors.is_empty();
        self.compositor.protocols.idle_notifier_state.set_is_inhibited(inhibited);
    }

    pub fn notify_idle_activity(&mut self) {
        let seats: Vec<_> = self.compositor.seats.values().cloned().collect();
        for seat in seats {
            self.compositor.protocols.idle_notifier_state.notify_activity(&seat);
        }
    }
}

#[cfg(test)]
mod tests {
    use wayland_client::protocol::{wl_compositor::WlCompositor, wl_surface::WlSurface};
    use wayland_protocols::wp::idle_inhibit::zv1::client::{zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1, zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1};

    use crate::compositor::headless_session::{HeadlessHazel, Recorded, TestConnection};

    fn inhibiting_surface(client: &mut TestConnection) -> (WlSurface, ZwpIdleInhibitorV1) {
        let compositor: WlCompositor = client.bind();
        let manager: ZwpIdleInhibitManagerV1 = client.bind();
        let surface = compositor.create_surface(&client.handle(), Recorded);
        let inhibitor = manager.create_inhibitor(&surface, &client.handle(), Recorded);
        (surface, inhibitor)
    }

    fn is_inhibited(server: &mut HeadlessHazel) -> bool {
        server.hazel.compositor.protocols.idle_notifier_state.is_inhibited()
    }

    #[test]
    fn a_client_that_disconnects_stops_inhibiting_idle() {
        let mut server = HeadlessHazel::start();
        let mut client = server.connect();
        inhibiting_surface(&mut client);
        client.roundtrip(&mut server).unwrap();
        assert!(is_inhibited(&mut server));

        drop(client);
        server.turn();
        server.turn();
        assert!(!is_inhibited(&mut server));
    }

    #[test]
    fn destroying_the_surface_stops_inhibiting_idle() {
        let mut server = HeadlessHazel::start();
        let mut client = server.connect();
        let (surface, _inhibitor) = inhibiting_surface(&mut client);
        surface.destroy();
        client.roundtrip(&mut server).unwrap();
        assert!(!is_inhibited(&mut server));
    }

    #[test]
    fn a_surface_with_two_inhibitors_inhibits_until_both_are_gone() {
        let mut server = HeadlessHazel::start();
        let mut client = server.connect();
        let (surface, first) = inhibiting_surface(&mut client);
        let manager: ZwpIdleInhibitManagerV1 = client.bind();
        let second = manager.create_inhibitor(&surface, &client.handle(), Recorded);
        first.destroy();
        client.roundtrip(&mut server).unwrap();
        assert!(is_inhibited(&mut server));

        second.destroy();
        client.roundtrip(&mut server).unwrap();
        assert!(!is_inhibited(&mut server));
    }
}
