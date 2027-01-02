use smithay::{
    backend::input::{ButtonState, KeyState},
    input::{keyboard::KeyboardHandle, pointer::PointerHandle},
};
use tracing::error;

use crate::compositor::Hazel;

impl Hazel {
    pub fn release_held_inputs(&mut self) {
        self.cancel_all_touches();
        let seats: Vec<_> = self.compositor.seats.values().cloned().collect();
        for seat in seats {
            if let Some(keyboard) = seat.get_keyboard() {
                self.release_held_keys(&keyboard);
            }
            if let Some(pointer) = seat.get_pointer() {
                self.release_held_buttons(&pointer);
            }
        }
    }

    fn release_held_keys(&mut self, keyboard: &KeyboardHandle<Self>) {
        let mut held: Vec<_> = keyboard.pressed_keys().into_iter().collect();
        held.sort_by_key(|keycode| keycode.raw());
        let time = self.compositor.presentation_clock.now().as_millis();
        for keycode in held {
            if let Err(e) = self.press_key(keyboard, None, keycode, KeyState::Released, time) {
                error!("Could not release held key {}: {e}", keycode.raw());
            }
        }
    }

    fn release_held_buttons(&mut self, pointer: &PointerHandle<Self>) {
        let held = self.compositor.pointers.get(pointer).map(|state| state.pressed_buttons.clone()).unwrap_or_default();
        let utime = self.compositor.presentation_clock.now().as_micros();
        for button in held.into_iter().rev() {
            if let Err(e) = self.press_pointer_button(pointer, None, button, ButtonState::Released, utime) {
                error!("Could not release held button {button}: {e}");
            }
        }
    }
}
