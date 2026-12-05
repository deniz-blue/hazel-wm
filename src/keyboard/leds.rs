use smithay::{input::keyboard::LedState, reexports::input as libinput};

use crate::compositor::state::HazelCompositor;

impl HazelCompositor {
    pub fn set_leds_of_keyboards_on(&mut self, seat_name: &str, leds: LedState) {
        let keyboards = self.input_devices.iter_mut().filter(|device| device.applied_seat() == Some(seat_name) && device.capabilities.has("keyboard"));
        for libinput_device in keyboards.filter_map(|device| device.libinput.as_mut()) {
            libinput_device.led_update(libinput::Led::from(leds));
        }
    }
}
