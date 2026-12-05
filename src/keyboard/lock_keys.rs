use smithay::input::keyboard::KeyboardHandle;

use crate::compositor::Hazel;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LockKeyState {
    pub caps_lock: bool,
    pub num_lock: bool,
}

impl LockKeyState {
    pub fn of(keyboard: &KeyboardHandle<Hazel>) -> Self {
        let modifiers = keyboard.modifier_state();
        Self { caps_lock: modifiers.caps_lock, num_lock: modifiers.num_lock }
    }
}

impl Hazel {
    pub fn restore_lock_keys(&mut self, seat_name: &str, keyboard: &KeyboardHandle<Self>, lock_keys: LockKeyState) {
        let mut modifiers = keyboard.modifier_state();
        modifiers.caps_lock = lock_keys.caps_lock;
        modifiers.num_lock = lock_keys.num_lock;
        // smithay's set_modifier_state neither tells the focused client nor calls SeatHandler::led_state_changed.
        keyboard.set_modifier_state(modifiers);
        keyboard.advertise_modifier_state(self);
        self.compositor.set_leds_of_keyboards_on(seat_name, keyboard.led_state());
    }
}
