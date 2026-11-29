use smithay::{
    backend::input::{Device, DeviceCapability},
    input::keyboard::XkbConfig,
};
use std::{collections::HashMap, error::Error as StdError};
use tracing::{error, info};

use crate::{
    core::{Hazel, input::pointer::PointerState},
    lua::api::{wm_input_keyboard::Keyboard as LuaKeyboard, wm_input_pointer::Pointer as LuaPointer},
};

impl Hazel {
    pub fn on_device_added(
        &mut self,
        device: impl Device,
    ) -> std::result::Result<(), Box<dyn StdError>> {
        let id = device.id();
        info!("Device added: {id}");

        let seat_to_assign = String::from("seat0");

        let mut seat = if let Some(seat) = self.compositor.seats.get(&seat_to_assign) {
            seat.clone()
        } else {
            info!("Creating new seat: {seat_to_assign}");
            let seat = self
                .compositor
                .smithay
                .seat_state
                .new_wl_seat(&self.display_handle, seat_to_assign.clone());
            self.compositor
                .seats
                .insert(seat_to_assign.clone(), seat.clone());
            seat
        };

        if device.has_capability(DeviceCapability::Keyboard) {
            info!("Adding keyboard capability to seat {seat_to_assign}");
            match seat.add_keyboard(
                XkbConfig::default(),
                self.compositor.key_repeat.delay,
                self.compositor.key_repeat.rate,
            ) {
                Ok(keyboard) => self
                    .wm()
                    .input
                    .events
                    .emit(String::from("new_keyboard"), LuaKeyboard(keyboard))?,
                Err(e) => error!("Could not add keyboard to seat {seat_to_assign}: {e}"),
            }
        }

        if device.has_capability(DeviceCapability::Pointer) {
            info!("Adding pointer capability to seat {seat_to_assign}");
            let pointer = seat.add_pointer();
            self.compositor
                .pointers
                .insert(pointer.clone(), PointerState::new());
            self.wm()
                .input
                .events
                .emit(String::from("new_pointer"), LuaPointer(pointer))?;
        }

        info!("Assigning device {id} to seat {seat_to_assign}");
        let assigned = SeatDevice {
            seat: seat_to_assign,
            keyboard: device.has_capability(DeviceCapability::Keyboard),
            pointer: device.has_capability(DeviceCapability::Pointer),
        };
        self.compositor.device_to_seat.insert(id, assigned);
        Ok(())
    }

    pub fn on_device_removed(
        &mut self,
        device: impl Device,
    ) -> std::result::Result<(), Box<dyn StdError>> {
        let id = device.id();
        info!("Device removed: {id}");

        let Some(removed) = self.compositor.device_to_seat.remove(&id) else {
            info!("Device {id} was not assigned to any seat");
            return Ok(());
        };
        let remaining = &self.compositor.device_to_seat;
        let takes_keyboard_away = removed.takes_keyboard_away(remaining);
        let takes_pointer_away = removed.takes_pointer_away(remaining);
        if let Some(seat) = self.compositor.seats.get_mut(&removed.seat) {
            info!("Removing device {id} from seat {}", removed.seat);
            if takes_keyboard_away {
                seat.remove_keyboard();
            }
            if takes_pointer_away {
                if let Some(pointer) = seat.get_pointer() {
                    self.compositor.pointers.remove(&pointer);
                }
                seat.remove_pointer();
            }
        }

        self.compositor.seats.retain(|seat_name, seat| {
            let has_keyboard = seat.get_keyboard().is_some();
            let has_pointer = seat.get_pointer().is_some();
            let has_touch = seat.get_touch().is_some();
            if !has_keyboard && !has_pointer && !has_touch {
                info!("Removing empty seat: {seat_name}");
                false
            } else {
                true
            }
        });

        Ok(())
    }
}

pub struct SeatDevice {
    pub seat: String,
    pub keyboard: bool,
    pub pointer: bool,
}

impl SeatDevice {
    pub fn takes_keyboard_away(&self, remaining: &HashMap<String, SeatDevice>) -> bool {
        self.keyboard && !remaining.values().any(|device| device.seat == self.seat && device.keyboard)
    }

    pub fn takes_pointer_away(&self, remaining: &HashMap<String, SeatDevice>) -> bool {
        self.pointer && !remaining.values().any(|device| device.seat == self.seat && device.pointer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(seat: &str, keyboard: bool, pointer: bool) -> SeatDevice {
        SeatDevice { seat: seat.to_owned(), keyboard, pointer }
    }

    #[test]
    fn removing_one_of_two_keyboards_keeps_the_seat_keyboard() {
        let mut devices = HashMap::from([
            ("laptop-keyboard".to_owned(), device("seat0", true, false)),
            ("usb-keyboard".to_owned(), device("seat0", true, false)),
            ("other-seat-keyboard".to_owned(), device("seat1", true, false)),
        ]);
        let first = devices.remove("usb-keyboard").unwrap();
        assert!(!first.takes_keyboard_away(&devices));
        let last = devices.remove("laptop-keyboard").unwrap();
        assert!(last.takes_keyboard_away(&devices));
    }

    #[test]
    fn a_keyboard_with_a_touchpad_keeps_the_pointer_while_a_mouse_remains() {
        let mut devices = HashMap::from([
            ("keyboard-with-touchpad".to_owned(), device("seat0", true, true)),
            ("mouse".to_owned(), device("seat0", false, true)),
        ]);
        let removed = devices.remove("keyboard-with-touchpad").unwrap();
        assert!(removed.takes_keyboard_away(&devices));
        assert!(!removed.takes_pointer_away(&devices));
    }
}
