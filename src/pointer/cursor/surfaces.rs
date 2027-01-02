use std::time::Duration;

use smithay::{
    backend::input::TouchSlot,
    desktop::utils::send_frames_surface_tree,
    input::{
        Seat,
        pointer::{CursorImageStatus, CursorImageSurfaceData, PointerHandle},
        touch::TouchHandle,
    },
    output::Output,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{IsAlive, Logical, Point},
    wayland::compositor::{SurfaceAttributes, with_states},
};

use crate::{
    compositor::{Hazel, state::HazelCompositor},
    locking::LockRecovering,
    pointer::state::PointerState,
    touch::{FingerDrag, TouchState},
};

#[derive(Debug)]
pub struct DragIcon {
    pub surface: WlSurface,
    pub offset_from_drag_point: Point<i32, Logical>,
}

impl PointerState {
    pub fn drawn_app_cursor_surface(&self, pointer: &PointerHandle<Hazel>) -> Option<&WlSurface> {
        match (&self.cursor.shape, self.app_cursor(pointer)) {
            (None, CursorImageStatus::Surface(surface)) if surface.alive() => Some(surface),
            _ => None,
        }
    }

    pub fn live_drag_icon(&self) -> Option<&DragIcon> {
        self.drag_icon.as_ref().filter(|icon| icon.surface.alive())
    }
}

pub fn cursor_hotspot(surface: &WlSurface) -> Point<i32, Logical> {
    with_states(surface, |states| states.data_map.get::<CursorImageSurfaceData>().map(|data| data.lock_recovering().hotspot)).unwrap_or_default()
}

fn take_buffer_offset(surface: &WlSurface) -> Point<i32, Logical> {
    with_states(surface, |states| states.cached_state.get::<SurfaceAttributes>().current().buffer_delta.take()).unwrap_or_default()
}

fn move_cursor_hotspot(surface: &WlSurface, buffer_offset: Point<i32, Logical>) {
    with_states(surface, |states| {
        if let Some(data) = states.data_map.get::<CursorImageSurfaceData>() {
            data.lock_recovering().hotspot -= buffer_offset;
        }
    });
}

impl HazelCompositor {
    pub fn follow_buffer_offset_of_pointer_surface(&mut self, surface: &WlSurface) {
        for state in self.pointers.values_mut() {
            if let Some(icon) = state.drag_icon.as_mut().filter(|icon| &icon.surface == surface) {
                icon.offset_from_drag_point += take_buffer_offset(surface);
            } else if matches!(&state.app_cursor_image, CursorImageStatus::Surface(cursor) if cursor == surface) {
                move_cursor_hotspot(surface, take_buffer_offset(surface));
            }
        }
        for drag in self.touches.values_mut().filter_map(|state| state.drag.as_mut()).filter(|drag| &drag.icon.surface == surface) {
            drag.icon.offset_from_drag_point += take_buffer_offset(surface);
        }
    }

    pub fn pointer_surfaces_on(&self, output: &Output) -> impl Iterator<Item = &WlSurface> {
        let area = self.drawn_view_of(output).map(|view| view.area);
        let on_output = self.pointers.iter().filter(move |(pointer, _)| area.is_some_and(|area| area.contains(pointer.current_location())));
        let dragged_by_finger =
            self.touches.values().filter_map(TouchState::dragging_finger).filter(move |(finger, _)| area.is_some_and(|area| area.contains(finger.position)));
        on_output
            .flat_map(|(pointer, state)| state.drawn_app_cursor_surface(pointer).into_iter().chain(state.live_drag_icon().map(|icon| &icon.surface)))
            .chain(dragged_by_finger.map(|(_, icon)| &icon.surface))
    }

    pub fn send_pointer_surface_frame_callbacks(&self, output: &Output) {
        let time = Duration::from(self.presentation_clock.now());
        for surface in self.pointer_surfaces_on(output) {
            send_frames_surface_tree(surface, output, time, Some(Duration::ZERO), |_, _| Some(output.clone()));
        }
    }

    pub fn set_drag_icon(&mut self, seat: &Seat<Hazel>, surface: Option<WlSurface>) {
        if let Some(state) = seat.get_pointer().and_then(|pointer| self.pointers.get_mut(&pointer)) {
            state.drag_icon = surface.map(|surface| DragIcon { surface, offset_from_drag_point: Point::default() });
        }
    }

    pub fn set_finger_drag_icon(&mut self, touch: &TouchHandle<Hazel>, slot: TouchSlot, surface: Option<WlSurface>) {
        if let Some(state) = self.touches.get_mut(touch) {
            state.drag = surface.map(|surface| FingerDrag { slot, icon: DragIcon { surface, offset_from_drag_point: Point::default() } });
        }
    }

    pub fn end_drag_icons_of(&mut self, seat: &Seat<Hazel>) {
        self.set_drag_icon(seat, None);
        if let Some(state) = seat.get_touch().and_then(|touch| self.touches.get_mut(&touch)) {
            state.drag = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use smithay::{
        backend::input::{ButtonState, InputTime},
        input::pointer::{CursorImageStatus, PointerHandle},
        output::Output,
    };
    use wayland_client::protocol::{
        wl_compositor::WlCompositor, wl_data_device_manager::WlDataDeviceManager, wl_pointer::WlPointer, wl_seat::WlSeat, wl_surface::WlSurface,
    };

    use crate::{
        compositor::{
            Hazel,
            headless_session::{HeadlessHazel, Recorded, TestConnection},
        },
        pointer::cursor::surfaces::cursor_hotspot,
    };

    const LEFT_BUTTON: u32 = 0x110;

    struct HoveringClient {
        server: HeadlessHazel,
        client: TestConnection,
        output: Output,
        pointer: PointerHandle<Hazel>,
        wl_pointer: WlPointer,
        seat: WlSeat,
        window: WlSurface,
    }

    impl HoveringClient {
        fn start() -> Self {
            let mut server = HeadlessHazel::start();
            let output = server.add_output("A", 800, 600);
            let pointer = server.hazel.compositor.seats["seat0"].get_pointer().unwrap();
            let mut client = server.connect();
            let seat: WlSeat = client.bind();
            let wl_pointer = seat.get_pointer(&client.handle(), Recorded);
            let window = client.map_window(&mut server, (100, 100));
            server.execute(|hazel| hazel.move_pointer(&pointer, (10.0, 10.0).into(), InputTime::from_millis(0)).unwrap());
            client.roundtrip(&mut server).unwrap();
            Self { server, client, output, pointer, wl_pointer, seat, window }
        }

        fn surface_with_a_buffer(&mut self) -> WlSurface {
            let compositor: WlCompositor = self.client.bind();
            let surface = compositor.create_surface(&self.client.handle(), Recorded);
            let buffer = self.client.shm_buffer((16, 16), 64);
            surface.attach(Some(&buffer), 0, 0);
            surface
        }

        fn press(&mut self, state: ButtonState) {
            let pointer = self.pointer.clone();
            self.server.execute(|hazel| hazel.press_pointer_button(&pointer, None, LEFT_BUTTON, state, InputTime::from_millis(0)).unwrap());
            self.client.roundtrip(&mut self.server).unwrap();
        }

        fn start_drag(&mut self, icon: &WlSurface) {
            self.press(ButtonState::Pressed);
            let manager: WlDataDeviceManager = self.client.bind();
            let device = manager.get_data_device(&self.seat, &self.client.handle(), Recorded);
            device.start_drag(None, &self.window, Some(icon), self.client.latest_serial("wl_pointer.Button"));
            icon.commit();
            self.client.roundtrip(&mut self.server).unwrap();
        }

        fn is_asked_for_a_frame(&mut self, surface: &WlSurface) -> bool {
            self.client.client.received.clear();
            surface.frame(&self.client.handle(), Recorded);
            surface.commit();
            self.client.roundtrip(&mut self.server).unwrap();
            let output = self.output.clone();
            self.server.execute(|hazel| hazel.compositor.send_frame_callbacks(&output));
            self.client.roundtrip(&mut self.server).unwrap();
            self.client.has_received("wl_callback.Done")
        }
    }

    #[test]
    fn a_cursor_drawn_by_the_app_is_asked_for_frames() {
        let mut hovering = HoveringClient::start();
        let cursor = hovering.surface_with_a_buffer();
        hovering.wl_pointer.set_cursor(hovering.client.latest_serial("wl_pointer.Enter"), Some(&cursor), 4, 4);
        assert!(hovering.is_asked_for_a_frame(&cursor));
    }

    #[test]
    fn a_drag_icon_is_asked_for_frames_until_the_drop() {
        let mut hovering = HoveringClient::start();
        let icon = hovering.surface_with_a_buffer();
        hovering.start_drag(&icon);
        assert!(hovering.is_asked_for_a_frame(&icon));
        hovering.press(ButtonState::Released);
        assert!(!hovering.is_asked_for_a_frame(&icon));
    }

    #[test]
    fn a_buffer_offset_moves_the_cursor_hotspot_and_the_drag_icon() {
        let mut hovering = HoveringClient::start();
        let cursor = hovering.surface_with_a_buffer();
        hovering.wl_pointer.set_cursor(hovering.client.latest_serial("wl_pointer.Enter"), Some(&cursor), 4, 4);
        cursor.offset(1, 2);
        cursor.commit();
        let icon = hovering.surface_with_a_buffer();
        hovering.start_drag(&icon);
        icon.offset(5, -6);
        icon.commit();
        hovering.client.roundtrip(&mut hovering.server).unwrap();

        let state = &hovering.server.hazel.compositor.pointers[&hovering.pointer];
        let CursorImageStatus::Surface(cursor) = &state.app_cursor_image else { panic!("no cursor surface") };
        assert_eq!(cursor_hotspot(cursor), (3, 2).into());
        assert_eq!(state.live_drag_icon().unwrap().offset_from_drag_point, (5, -6).into());
    }
}
