use smithay::{
    input::{Seat as SmithaySeat, SeatHandler, SeatState, keyboard::LedState, pointer::CursorImageStatus, tablet::TabletSeatHandler},
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    wayland::selection::{data_device::set_data_device_focus, primary_selection::set_primary_focus},
};

use crate::compositor::Hazel;

impl SeatHandler for Hazel {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.compositor.protocols.seat_state
    }

    fn focus_changed(&mut self, seat: &SmithaySeat<Self>, focused: Option<&WlSurface>) {
        self.apply_keyboard_focus(seat, focused);
    }

    fn led_state_changed(&mut self, seat: &SmithaySeat<Self>, led_state: LedState) {
        self.compositor.set_leds_of_keyboards_on(seat.name(), led_state);
    }

    fn cursor_image(&mut self, seat: &SmithaySeat<Self>, image: CursorImageStatus) {
        tracing::trace!(?image, "cursor image updated");
        if let Some(pointer) = seat.get_pointer() {
            let state = self.compositor.pointers.entry(pointer.clone()).or_default();
            if state.app_cursor_image == image {
                return;
            }
            state.app_cursor_image = image;
            if !self.compositor.pending_cursor_shape_changes.contains(&pointer) {
                self.compositor.pending_cursor_shape_changes.push(pointer);
            }
        }
    }
}

impl TabletSeatHandler for Hazel {
    type ToolFocus = WlSurface;
}

impl Hazel {
    pub fn apply_keyboard_focus(&mut self, seat: &SmithaySeat<Self>, focused: Option<&WlSurface>) {
        let client = focused.and_then(|surface| self.client_of(surface));
        set_data_device_focus(&self.display_handle, seat, client.clone());
        set_primary_focus(&self.display_handle, seat, client);

        let window = focused.and_then(|surface| self.compositor.window_of_surface(surface));
        self.compositor.pending_focus_changes.push((seat.name().to_owned(), window));
    }
}
