use smithay::{
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    wayland::{
        idle_inhibit::IdleInhibitHandler,
        idle_notify::{IdleNotifierHandler, IdleNotifierState},
    },
};

use crate::{
    compositor::{Hazel, state::HazelCompositor},
    surface::shown_on_output::ShownOnOutput,
};

impl IdleNotifierHandler for Hazel {
    fn idle_notifier_state(&mut self) -> &mut IdleNotifierState<Self> {
        &mut self.compositor.protocols.idle_notifier_state
    }
}

impl IdleInhibitHandler for Hazel {
    fn inhibit(&mut self, surface: WlSurface) {
        self.compositor.idle_inhibitors.push(surface);
    }

    fn uninhibit(&mut self, surface: WlSurface) {
        if let Some(index) = self.compositor.idle_inhibitors.iter().position(|inhibiting| inhibiting == &surface) {
            self.compositor.idle_inhibitors.swap_remove(index);
        }
    }
}

impl HazelCompositor {
    fn shows_an_idle_inhibitor(&self) -> bool {
        !self.idle_inhibitors.is_empty()
            && self.space.outputs().any(|output| {
                let mut shown = false;
                self.for_each_shown_on(output, |item| {
                    let mut inhibits = false;
                    item.with_surfaces(&mut |surface, _| inhibits |= self.idle_inhibitors.contains(surface));
                    shown |= inhibits && !matches!(item, ShownOnOutput::Window(window) if self.is_window_completely_covered(window));
                });
                shown
            })
    }
}

impl Hazel {
    pub fn forget_idle_inhibitors_of(&mut self, surface: &WlSurface) {
        self.compositor.idle_inhibitors.retain(|inhibiting| inhibiting != surface);
    }

    pub fn update_idle_inhibition(&mut self) {
        let inhibited = self.compositor.shows_an_idle_inhibitor();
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
    use std::{
        thread,
        time::{Duration, Instant},
    };

    use wayland_client::protocol::{wl_compositor::WlCompositor, wl_seat::WlSeat, wl_surface::WlSurface};
    use wayland_protocols::{
        ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1,
        wp::idle_inhibit::zv1::client::{zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1, zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1},
    };

    use crate::compositor::headless_session::{HeadlessHazel, Recorded, TestConnection};

    const IDLED: &str = "ext_idle_notification_v1.Idled";

    fn server_with_an_output() -> HeadlessHazel {
        let mut server = HeadlessHazel::start();
        server.add_output("A", 800, 600);
        server
    }

    fn inhibit(server: &mut HeadlessHazel, client: &mut TestConnection, surface: &WlSurface) -> ZwpIdleInhibitorV1 {
        let manager: ZwpIdleInhibitManagerV1 = client.bind();
        let inhibitor = manager.create_inhibitor(surface, &client.handle(), Recorded);
        client.roundtrip(server).unwrap();
        inhibitor
    }

    fn inhibiting_window(server: &mut HeadlessHazel, client: &mut TestConnection) -> (WlSurface, ZwpIdleInhibitorV1) {
        let surface = client.map_window(server, (200, 150));
        let inhibitor = inhibit(server, client, &surface);
        (surface, inhibitor)
    }

    fn is_inhibited(server: &mut HeadlessHazel) -> bool {
        server.hazel.compositor.protocols.idle_notifier_state.is_inhibited()
    }

    fn notify_when_idle_for(server: &mut HeadlessHazel, client: &mut TestConnection, milliseconds: u32) {
        let notifier: ExtIdleNotifierV1 = client.bind();
        let seat: WlSeat = client.bind();
        notifier.get_idle_notification(milliseconds, &seat, &client.handle(), Recorded);
        client.roundtrip(server).unwrap();
    }

    fn wait(server: &mut HeadlessHazel, client: &mut TestConnection, milliseconds: u64) {
        let end = Instant::now() + Duration::from_millis(milliseconds);
        while Instant::now() < end {
            server.turn();
            thread::sleep(Duration::from_millis(5));
        }
        client.roundtrip(server).unwrap();
    }

    fn run(server: &mut HeadlessHazel, code: &str) {
        server.execute(|hazel| hazel.lua.lua.load(code).exec()).unwrap();
        server.turn();
    }

    fn set_window_visible(server: &mut HeadlessHazel, visible: bool) {
        run(server, &format!("wm.windows[1].box.visible = {visible}"));
    }

    fn map_opaque_window(server: &mut HeadlessHazel, client: &mut TestConnection, (width, height): (i32, i32)) {
        let compositor: WlCompositor = client.bind();
        let surface = client.map_window(server, (width, height));
        let region = compositor.create_region(&client.handle(), Recorded);
        region.add(0, 0, width, height);
        surface.set_opaque_region(Some(&region));
        client.attach_and_commit(server, &surface, (width, height));
    }

    #[test]
    fn a_window_inhibits_idle_only_while_opaque_windows_leave_some_of_it_bare() {
        let mut server = server_with_an_output();
        let mut client = server.connect();
        inhibiting_window(&mut server, &mut client);
        map_opaque_window(&mut server, &mut client, (200, 150));
        assert!(!is_inhibited(&mut server));

        run(&mut server, "wm.windows[2].box.position = Point(100, 0)");
        assert!(is_inhibited(&mut server));

        map_opaque_window(&mut server, &mut client, (100, 150));
        assert!(!is_inhibited(&mut server));
    }

    #[test]
    fn a_window_seen_through_the_one_in_front_of_it_inhibits_idle() {
        let mut server = server_with_an_output();
        let mut client = server.connect();
        inhibiting_window(&mut server, &mut client);
        client.map_window(&mut server, (200, 150));
        assert!(is_inhibited(&mut server));

        map_opaque_window(&mut server, &mut client, (200, 150));
        assert!(!is_inhibited(&mut server));

        run(&mut server, "wm.windows[3].box.opacity = 0.9");
        assert!(is_inhibited(&mut server));

        run(&mut server, "wm.windows[3].box.opacity = 1 wm.windows[3].box.corner_radius = 8");
        assert!(is_inhibited(&mut server));
    }

    #[test]
    fn a_fullscreen_window_covers_one_that_was_raised_above_it() {
        let mut server = server_with_an_output();
        let mut client = server.connect();
        inhibiting_window(&mut server, &mut client);
        map_opaque_window(&mut server, &mut client, (200, 150));
        run(&mut server, r#"local video, other = wm.windows[1], wm.windows[2] other.states:set("fullscreen", true) video.box:raise()"#);
        assert!(!is_inhibited(&mut server));
    }

    #[test]
    fn a_covered_window_that_is_also_shown_in_a_picture_inhibits_idle() {
        let mut server = server_with_an_output();
        let mut client = server.connect();
        inhibiting_window(&mut server, &mut client);
        map_opaque_window(&mut server, &mut client, (200, 150));
        run(&mut server, "wm.outputs[1].drawables:add(DrawableWindow({ window = wm.windows[1], size = Size(20, 15) }))");
        assert!(is_inhibited(&mut server));
    }

    #[test]
    fn a_surface_that_is_not_shown_does_not_inhibit_idle() {
        let mut server = server_with_an_output();
        let mut client = server.connect();
        let compositor: WlCompositor = client.bind();
        let surface = compositor.create_surface(&client.handle(), Recorded);
        inhibit(&mut server, &mut client, &surface);
        assert!(!is_inhibited(&mut server));
    }

    #[test]
    fn a_window_inhibits_idle_only_while_it_is_shown() {
        let mut server = server_with_an_output();
        let mut client = server.connect();
        inhibiting_window(&mut server, &mut client);
        notify_when_idle_for(&mut server, &mut client, 100);
        wait(&mut server, &mut client, 300);
        assert!(!client.has_received(IDLED));

        set_window_visible(&mut server, false);
        wait(&mut server, &mut client, 300);
        assert!(client.has_received(IDLED));

        set_window_visible(&mut server, true);
        client.roundtrip(&mut server).unwrap();
        assert!(is_inhibited(&mut server));
        assert!(client.has_received("ext_idle_notification_v1.Resumed"));
    }

    #[test]
    fn showing_a_window_again_stops_a_running_idle_timer() {
        let mut server = server_with_an_output();
        let mut client = server.connect();
        notify_when_idle_for(&mut server, &mut client, 500);
        inhibiting_window(&mut server, &mut client);
        wait(&mut server, &mut client, 600);
        assert!(!client.has_received(IDLED));

        set_window_visible(&mut server, false);
        wait(&mut server, &mut client, 100);
        set_window_visible(&mut server, true);
        wait(&mut server, &mut client, 600);
        assert!(!client.has_received(IDLED));

        set_window_visible(&mut server, false);
        wait(&mut server, &mut client, 700);
        assert!(client.has_received(IDLED));
    }

    #[test]
    fn a_client_that_disconnects_stops_inhibiting_idle() {
        let mut server = server_with_an_output();
        let mut client = server.connect();
        inhibiting_window(&mut server, &mut client);
        assert!(is_inhibited(&mut server));

        server.disconnect(client);
        assert!(!is_inhibited(&mut server));
    }

    #[test]
    fn destroying_the_surface_stops_inhibiting_idle() {
        let mut server = server_with_an_output();
        let mut client = server.connect();
        let (surface, _inhibitor) = inhibiting_window(&mut server, &mut client);
        assert!(is_inhibited(&mut server));
        surface.destroy();
        client.roundtrip(&mut server).unwrap();
        assert!(!is_inhibited(&mut server));
    }

    #[test]
    fn a_surface_with_two_inhibitors_inhibits_until_both_are_gone() {
        let mut server = server_with_an_output();
        let mut client = server.connect();
        let (surface, first) = inhibiting_window(&mut server, &mut client);
        let second = inhibit(&mut server, &mut client, &surface);
        first.destroy();
        client.roundtrip(&mut server).unwrap();
        assert!(is_inhibited(&mut server));

        second.destroy();
        client.roundtrip(&mut server).unwrap();
        assert!(!is_inhibited(&mut server));
    }
}
