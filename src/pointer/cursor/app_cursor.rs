use smithay::{
    input::pointer::{CursorImageStatus, PointerHandle},
    reexports::wayland_server::protocol::wl_surface::WlSurface,
};

use crate::{
    compositor::Hazel,
    pointer::{constraints::is_pointer_locked, state::PointerState},
};

impl PointerState {
    pub fn set_app_cursor(&mut self, pointer: &PointerHandle<Hazel>, image: CursorImageStatus) {
        if image == CursorImageStatus::Hidden {
            self.app_hid_cursor_at_enter = pointer.last_enter();
        }
        self.app_cursor_image = image;
    }

    pub fn forget_cursor_hidden_before_constraint(&mut self, pointer: &PointerHandle<Hazel>, surface: &WlSurface) {
        if pointer.current_focus().as_ref() == Some(surface) {
            self.app_hid_cursor_at_enter = pointer.last_enter().filter(|_| self.app_cursor_image == CursorImageStatus::Hidden);
        }
    }

    pub fn app_cursor(&self, pointer: &PointerHandle<Hazel>) -> &CursorImageStatus {
        let hid_it = self.app_hid_cursor_at_enter.is_some_and(|serial| pointer.last_enter() == Some(serial));
        if hid_it && is_pointer_locked(pointer) { &CursorImageStatus::Hidden } else { &self.app_cursor_image }
    }

    pub fn report_app_cursor_change(&mut self, pointer: &PointerHandle<Hazel>) -> bool {
        let current = self.app_cursor(pointer).clone();
        let changed = current != self.reported_app_cursor;
        self.reported_app_cursor = current;
        changed
    }
}
