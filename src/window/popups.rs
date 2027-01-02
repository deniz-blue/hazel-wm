use std::cell::RefCell;

use smithay::{
    desktop::{
        PopupGrab, PopupKeyboardGrab, PopupKind, PopupPointerGrab, PopupUngrabStrategy, WindowSurfaceType, find_popup_root_surface, get_popup_toplevel_coords,
        layer_map_for_output,
    },
    input::{Seat, pointer::Focus},
    reexports::wayland_server::{
        Resource,
        protocol::{wl_seat::WlSeat, wl_surface::WlSurface},
    },
    utils::{Logical, Point, Rectangle, SERIAL_COUNTER, Serial},
    wayland::shell::xdg::PopupSurface,
};

use crate::{
    compositor::{Hazel, state::HazelCompositor},
    window::shell_window::ShellWindow,
};

struct PopupRoot {
    origin: Point<i32, Logical>,
    bounds: Rectangle<i32, Logical>,
}

impl HazelCompositor {
    fn popup_root(&self, root: &WlSurface) -> Option<PopupRoot> {
        if let Some(window) = self.space.elements().find(|w| w.root_surface().as_ref() == Some(root)) {
            let bounds = self
                .space
                .outputs_for_element(window)
                .iter()
                .filter_map(|output| self.space.output_geometry(output))
                .reduce(smithay::utils::Rectangle::merge)?;
            let origin = self.space.element_geometry(window)?.loc;
            return Some(PopupRoot { origin, bounds });
        }

        self.space.outputs().find_map(|output| {
            let bounds = self.space.output_geometry(output)?;
            let map = layer_map_for_output(output);
            let layer = map.layer_for_surface(root, WindowSurfaceType::TOPLEVEL)?;
            let origin = map.layer_geometry(layer)?.loc + bounds.loc;
            Some(PopupRoot { origin, bounds })
        })
    }

    pub fn unconstrain_popup(&self, popup: &PopupSurface) {
        let kind = PopupKind::Xdg(popup.clone());
        let Ok(root) = find_popup_root_surface(&kind) else {
            return;
        };
        let Some(root) = self.popup_root(&root) else {
            return;
        };

        let mut target = root.bounds;
        target.loc -= get_popup_toplevel_coords(&kind) + root.origin;

        popup.with_pending_state(|state| {
            state.geometry = state.positioner.get_unconstrained_geometry(target);
        });
    }
}

#[derive(Default)]
struct LatestPopupGrab(RefCell<Option<PopupGrab<Hazel>>>);

impl Hazel {
    pub fn grab_popup(&mut self, popup: PopupSurface, seat: &WlSeat, serial: Serial) {
        let Some(seat) = Seat::<Self>::from_resource(seat) else {
            return;
        };
        let kind = PopupKind::Xdg(popup);
        let Ok(root) = find_popup_root_surface(&kind) else {
            return;
        };
        let Ok(mut grab) = self.compositor.protocols.popups.grab_popup(root, kind, &seat, serial) else {
            return;
        };

        if let Some(keyboard) = seat.get_keyboard() {
            let owned_by_other_grab = keyboard.is_grabbed() && !(keyboard.has_grab(serial) || keyboard.has_grab(grab.previous_serial().unwrap_or(serial)));
            if owned_by_other_grab {
                grab.ungrab(PopupUngrabStrategy::All);
                return;
            }
            keyboard.set_focus(self, grab.current_grab(), serial);
            keyboard.set_grab(self, PopupKeyboardGrab::new(&grab), serial);
        }

        if let Some(pointer) = seat.get_pointer() {
            let owned_by_other_grab =
                pointer.is_grabbed() && !(pointer.has_grab(serial) || pointer.has_grab(grab.previous_serial().unwrap_or_else(|| grab.serial())));
            if owned_by_other_grab {
                grab.ungrab(PopupUngrabStrategy::All);
                return;
            }
            pointer.set_grab(self, PopupPointerGrab::new(&grab), serial, Focus::Keep);
        }
        seat.user_data().get_or_insert(LatestPopupGrab::default).0.replace(Some(grab));
    }

    pub fn dismiss_popups_outside(&mut self, seat: &Seat<Self>, touched: Option<&WlSurface>) {
        let Some(mut grab) = seat.user_data().get::<LatestPopupGrab>().and_then(|latest| latest.0.borrow().clone()) else {
            return;
        };
        if grab.has_ended() {
            return;
        }
        let Some(popup) = grab.current_grab() else { return };
        if touched.is_some_and(|surface| surface.id().same_client_as(&popup.id())) {
            return;
        }
        let serial = grab.serial();
        grab.ungrab(PopupUngrabStrategy::All);
        if let Some(pointer) = seat.get_pointer().filter(|pointer| pointer.has_grab(serial)) {
            let time = self.compositor.input_time_now();
            pointer.unset_grab(self, SERIAL_COUNTER.next_serial(), time);
        }
    }
}

#[cfg(test)]
mod tests {
    use smithay::{
        backend::input::{ButtonState, InputTime},
        input::pointer::PointerHandle,
    };
    use wayland_client::protocol::{wl_compositor::WlCompositor, wl_seat::WlSeat, wl_surface::WlSurface};
    use wayland_protocols::xdg::shell::client::{
        xdg_popup::XdgPopup,
        xdg_positioner::{Anchor, Gravity},
        xdg_surface::XdgSurface,
        xdg_wm_base::XdgWmBase,
    };

    use crate::compositor::{
        Hazel,
        headless_session::{HeadlessHazel, Recorded, TestConnection},
    };

    const LEFT_BUTTON: u32 = 0x110;

    struct OpenMenu {
        server: HeadlessHazel,
        client: TestConnection,
        pointer: PointerHandle<Hazel>,
        popup: XdgPopup,
        shell_surface: XdgSurface,
        surface: WlSurface,
    }

    impl OpenMenu {
        fn over_a_window() -> Self {
            let mut server = HeadlessHazel::start();
            server.add_output("A", 800, 600);
            let pointer = server.hazel.compositor.seats["seat0"].get_pointer().unwrap();
            let mut client = server.connect();
            let seat: WlSeat = client.bind();
            seat.get_pointer(&client.handle(), Recorded);
            let (_, window_shell_surface, _) = client.map_toplevel(&mut server, (200, 200));
            server.execute(|hazel| hazel.move_pointer(&pointer, (10.0, 10.0).into(), InputTime::from_millis(0)).unwrap());
            for state in [ButtonState::Pressed, ButtonState::Released] {
                server.execute(|hazel| hazel.press_pointer_button(&pointer, None, LEFT_BUTTON, state, InputTime::from_millis(0)).unwrap());
            }
            client.roundtrip(&mut server).unwrap();

            let compositor: WlCompositor = client.bind();
            let shell: XdgWmBase = client.bind();
            let positioner = shell.create_positioner(&client.handle(), Recorded);
            positioner.set_size(30, 30);
            positioner.set_anchor_rect(40, 40, 1, 1);
            positioner.set_anchor(Anchor::BottomRight);
            positioner.set_gravity(Gravity::BottomRight);
            let surface = compositor.create_surface(&client.handle(), Recorded);
            let shell_surface = shell.get_xdg_surface(&surface, &client.handle(), Recorded);
            let popup = shell_surface.get_popup(Some(&window_shell_surface), &positioner, &client.handle(), Recorded);
            popup.grab(&seat, client.latest_serial("wl_pointer.Button"));
            surface.commit();
            client.roundtrip(&mut server).unwrap();
            shell_surface.ack_configure(client.latest_serial("xdg_surface.Configure"));
            let buffer = client.shm_buffer((30, 30), 120);
            surface.attach(Some(&buffer), 0, 0);
            surface.commit();
            client.roundtrip(&mut server).unwrap();
            Self { server, client, pointer, popup, shell_surface, surface }
        }

        fn point_at(&mut self, position: (f64, f64)) {
            let pointer = self.pointer.clone();
            self.server.execute(|hazel| hazel.move_pointer(&pointer, position.into(), InputTime::from_millis(0)).unwrap());
            self.client.roundtrip(&mut self.server).unwrap();
        }

        fn close(&mut self) {
            self.client.client.received.clear();
            self.popup.destroy();
            self.shell_surface.destroy();
            self.surface.destroy();
            self.client.roundtrip(&mut self.server).unwrap();
        }
    }

    #[test]
    fn closing_the_menu_under_the_pointer_puts_the_pointer_back_on_the_window() {
        let mut menu = OpenMenu::over_a_window();
        menu.point_at((50.0, 50.0));
        menu.close();
        assert!(menu.client.has_received("wl_pointer.Enter"), "{:?}", menu.client.client.received);
        menu.point_at((120.0, 130.0));
        assert!(menu.client.has_received("surface_x: 120.0, surface_y: 130.0"), "{:?}", menu.client.client.received);
    }

    #[test]
    fn a_finger_on_the_window_leaves_its_menu_open() {
        let mut menu = OpenMenu::over_a_window();
        menu.server.plug_in_touchscreen();

        menu.server.put_finger_down(0, 0.125, 0.25);
        menu.client.roundtrip(&mut menu.server).unwrap();

        assert!(!menu.client.has_received("xdg_popup.PopupDone"), "{:?}", menu.client.client.received);
    }

    #[test]
    fn a_finger_outside_the_app_closes_its_menu_and_the_pointer_is_free_again() {
        let mut menu = OpenMenu::over_a_window();
        menu.server.plug_in_touchscreen();

        menu.server.put_finger_down(0, 0.9, 0.9);
        menu.client.roundtrip(&mut menu.server).unwrap();

        assert!(menu.client.has_received("xdg_popup.PopupDone"), "{:?}", menu.client.client.received);
        assert!(!menu.pointer.is_grabbed());
        let keyboard = menu.server.hazel.compositor.seats["seat0"].get_keyboard().unwrap();
        assert!(!keyboard.is_grabbed());
    }

    #[test]
    fn the_first_pointer_motion_after_a_menu_closes_arrives() {
        let mut menu = OpenMenu::over_a_window();
        menu.close();
        menu.point_at((120.0, 130.0));
        assert!(menu.client.has_received("surface_x: 120.0, surface_y: 130.0"), "{:?}", menu.client.client.received);
    }
}
