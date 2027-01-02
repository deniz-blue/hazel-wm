use std::error::Error as StdError;

use smithay::{backend::input::Device, input::keyboard::XkbConfig};
use tracing::{error, info, warn};

use crate::{
    compositor::Hazel,
    input::{
        devices::{DEFAULT_SEAT_NAME, DeviceSettings, InputCapabilities, InputDevice, LibinputHandle, SettingsChanges},
        lua::devices::LuaInputDevice,
    },
    keyboard::{lock_keys::LockKeyState, settings::KeyboardSettings},
    lua::object_data::DataOwner,
    pointer::lua::Pointer as LuaPointer,
};

impl Hazel {
    pub fn on_device_added(&mut self, device: &(impl Device + LibinputHandle)) -> std::result::Result<(), Box<dyn StdError>> {
        self.add_input_device(InputDevice::new(device));
        Ok(())
    }

    pub fn add_input_device(&mut self, mut added: InputDevice) {
        info!("Device added: {} ({}) as input device {}", added.backend_id, added.name, added.id);
        added.staged = Some(added.default_settings());
        let id = added.id;
        self.compositor.input_devices.push(added);
        if let Err(e) = self.wm().input.events.emit("new_device", LuaInputDevice(id)) {
            error!("new_device handlers failed for input device {id}: {e}");
        }
        self.apply_staged_device_settings(id);
    }

    pub fn on_device_removed(&mut self, device: &impl Device) -> std::result::Result<(), Box<dyn StdError>> {
        self.remove_input_device(&device.id())
    }

    pub fn remove_input_device(&mut self, backend_id: &str) -> std::result::Result<(), Box<dyn StdError>> {
        info!("Device removed: {backend_id}");
        let Some(index) = self.compositor.input_devices.iter().position(|device| device.backend_id == backend_id) else {
            return Ok(());
        };
        let removed = self.compositor.input_devices.remove(index);
        if let Some(seat) = removed.applied_seat() {
            self.leave_seat(&removed.capabilities, seat);
        }
        self.close_input_device_in_lua(removed);
        Ok(())
    }

    pub fn announce_existing_devices(&mut self) {
        let ids: Vec<u64> = self
            .compositor
            .input_devices
            .iter_mut()
            .map(|device| {
                device.staged = Some(device.default_settings());
                device.id
            })
            .collect();
        for &id in &ids {
            if let Err(e) = self.wm().input.events.emit("new_device", LuaInputDevice(id)) {
                error!("new_device handlers failed for input device {id}: {e}");
            }
        }
        let pointers_before: Vec<_> = self.compositor.seats.values().filter_map(smithay::input::Seat::get_pointer).collect();
        for &id in &ids {
            self.apply_staged_device_settings(id);
        }
        let kept_pointers: Vec<_> = pointers_before.into_iter().filter(|pointer| self.compositor.pointers.contains_key(pointer)).collect();
        for pointer in kept_pointers {
            if let Err(e) = self.wm().input.events.emit("new_pointer", LuaPointer(pointer)) {
                error!("new_pointer handlers failed: {e}");
            }
        }
    }

    pub fn change_device_settings(&mut self, id: u64, change: impl FnOnce(&mut DeviceSettings) -> Result<(), String>) -> Result<(), String> {
        let device = self.compositor.input_device_mut(id).ok_or_else(|| format!("the input device {id} was unplugged"))?;
        if let Some(staged) = &mut device.staged {
            return change(staged);
        }
        let mut wanted = device.settings();
        change(&mut wanted)?;
        self.apply_device_settings(id, &wanted);
        Ok(())
    }

    fn apply_staged_device_settings(&mut self, id: u64) {
        if let Some(wanted) = self.compositor.input_device_mut(id).and_then(|device| device.staged.take()) {
            self.apply_device_settings(id, &wanted);
        }
    }

    fn apply_device_settings(&mut self, id: u64, wanted: &DeviceSettings) {
        let Some(device) = self.compositor.input_device_mut(id) else {
            return;
        };
        let changes = SettingsChanges::between(device.applied.as_ref(), wanted);
        if !changes.any() {
            return;
        }
        let previous_seat = device.applied_seat().map(ToOwned::to_owned);
        let capabilities = device.capabilities.clone();
        let brings_own_keymap = device.brings_own_keymap();
        let libinput = device.libinput.clone();
        device.applied = Some(wanted.clone());

        if changes.seat {
            info!("Input device {id} goes to seat {}", wanted.seat);
            if let Some(previous) = previous_seat {
                self.leave_seat(&capabilities, &previous);
            }
            self.join_seat(&capabilities, brings_own_keymap, wanted);
        } else if let (true, false, Some(keyboard)) = (changes.keyboard, brings_own_keymap, &wanted.keyboard) {
            self.configure_seat_keyboard(&wanted.seat, keyboard);
        }

        let Some(mut libinput) = libinput else {
            return;
        };
        if let (true, Some(enabled)) = (changes.tap_to_click, wanted.tap_to_click)
            && let Err(e) = libinput.config_tap_set_enabled(enabled)
        {
            warn!("Could not set tap to click on input device {id}: {e:?}");
        }
        if let (true, Some(enabled)) = (changes.natural_scroll, wanted.natural_scroll)
            && let Err(e) = libinput.config_scroll_set_natural_scroll_enabled(enabled)
        {
            warn!("Could not set natural scrolling on input device {id}: {e:?}");
        }
    }

    fn join_seat(&mut self, capabilities: &InputCapabilities, brings_own_keymap: bool, wanted: &DeviceSettings) {
        let mut seat = if let Some(seat) = self.compositor.seats.get(&wanted.seat) {
            seat.clone()
        } else {
            info!("Creating new seat: {}", wanted.seat);
            self.compositor.create_seat(&self.display_handle, &wanted.seat)
        };

        if let Some(keyboard) = wanted.keyboard.as_ref().filter(|_| capabilities.has("keyboard")) {
            if seat.get_keyboard().is_some() {
                if !brings_own_keymap {
                    self.configure_seat_keyboard(&wanted.seat, keyboard);
                }
            } else {
                match self.compositor.add_seat_keyboard(&mut seat, keyboard) {
                    Ok(seat_keyboard) => {
                        if let Some(lock_keys) = self.compositor.lock_keys_of_removed_seat_keyboards.remove(&wanted.seat) {
                            self.restore_lock_keys(&wanted.seat, &seat_keyboard, lock_keys);
                        }
                    }
                    Err(e) => error!("Could not add a keyboard to seat {}: {e}", wanted.seat),
                }
            }
            if let Some(seat_keyboard) = seat.get_keyboard() {
                self.compositor.set_leds_of_keyboards_on(&wanted.seat, seat_keyboard.led_state());
            }
        }

        if capabilities.has("touch") && seat.get_touch().is_none() {
            self.compositor.add_seat_touch(&mut seat);
        }

        if capabilities.has("pointer") && seat.get_pointer().is_none() {
            let pointer = self.compositor.add_seat_pointer(&mut seat);
            if let Err(e) = self.wm().input.events.emit("new_pointer", LuaPointer(pointer)) {
                error!("new_pointer handlers failed: {e}");
            }
        }
    }

    fn leave_seat(&mut self, capabilities: &InputCapabilities, seat_name: &str) {
        if capabilities.has("touch") {
            self.cancel_touches_left_behind(seat_name);
        }
        let touch_stays = self.compositor.input_devices.iter().any(|device| device.applied_seat() == Some(seat_name) && device.capabilities.has("touch"));
        if capabilities.has("touch") && !touch_stays {
            self.remove_seat_touch(seat_name);
        }
        if seat_name == DEFAULT_SEAT_NAME {
            return;
        }
        let on_seat = |capability: &str| {
            self.compositor.input_devices.iter().any(|device| device.applied_seat() == Some(seat_name) && device.capabilities.has(capability))
        };
        let keyboard_stays = on_seat("keyboard");
        let pointer_stays = on_seat("pointer");
        let seat_stays = self.compositor.input_devices.iter().any(|device| device.applied_seat() == Some(seat_name));
        let Some(mut seat) = self.compositor.seats.get(seat_name).cloned() else {
            return;
        };
        if capabilities.has("keyboard") && !keyboard_stays {
            if let Some(keyboard) = seat.get_keyboard() {
                self.compositor.lock_keys_of_removed_seat_keyboards.insert(seat_name.to_owned(), LockKeyState::of(&keyboard));
            }
            self.set_keyboard_focus(&seat, None);
            seat.remove_keyboard();
            self.compositor.seat_keyboard_settings.remove(seat_name);
        }
        if capabilities.has("pointer") && !pointer_stays {
            if let Some(pointer) = seat.get_pointer() {
                self.compositor.pointers.remove(&pointer);
            }
            seat.remove_pointer();
        }
        if !seat_stays {
            info!("Removing empty seat: {seat_name}");
            if let Some(seat) = self.compositor.seats.remove(seat_name) {
                if let Some(global) = seat.global() {
                    self.display_handle.remove_global::<Self>(global);
                }
                self.ensure_object_data(&DataOwner::Seat(seat.clone()));
                self.compositor.removed_seats.push(seat);
            }
            self.compositor.seat_keyboard_settings.remove(seat_name);
            self.compositor.clipboard.forget_seat(seat_name);
        }
    }

    fn remove_seat_touch(&mut self, seat_name: &str) {
        let Some(mut seat) = self.compositor.seats.get(seat_name).cloned() else { return };
        let Some(touch) = seat.get_touch() else { return };
        self.cancel_touches_of(&touch);
        self.compositor.touches.remove(&touch);
        seat.remove_touch();
    }

    pub fn drop_data_of_removed_seats(&mut self) {
        for seat in std::mem::take(&mut self.compositor.removed_seats) {
            self.drop_object_data(&DataOwner::Seat(seat));
        }
    }

    pub fn configure_seat_keyboard(&mut self, seat_name: &str, wanted: &KeyboardSettings) {
        let Some(keyboard) = self.compositor.seats.get(seat_name).and_then(smithay::input::Seat::get_keyboard) else {
            return;
        };
        let current = self.compositor.seat_keyboard_settings.get(seat_name).cloned();
        if current.as_ref().map(|current| &current.layout) != Some(&wanted.layout) {
            let config = XkbConfig { layout: &wanted.layout, ..XkbConfig::default() };
            let lock_keys = LockKeyState::of(&keyboard);
            if let Err(e) = keyboard.set_xkb_config(self, config) {
                error!("Could not load the keyboard layout {:?} on seat {seat_name}: {e}", wanted.layout);
                return;
            }
            self.restore_lock_keys(seat_name, &keyboard, lock_keys);
        }
        if current.as_ref().map(|current| current.repeat) != Some(wanted.repeat) {
            keyboard.change_repeat_info(wanted.repeat.rate, wanted.repeat.delay);
        }
        self.compositor.seat_keyboard_settings.insert(seat_name.to_owned(), wanted.clone());
    }
}
