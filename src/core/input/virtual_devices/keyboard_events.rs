use std::os::fd::OwnedFd;

use smithay::{
    backend::input::{KeyState, Keycode},
    input::keyboard::KeyboardHandle,
    reexports::wayland_server::protocol::wl_keyboard::WlKeyboard,
    utils::SERIAL_COUNTER,
};
use tracing::warn;

use crate::{
    core::{
        Hazel,
        input::virtual_devices::{
            backend_id_of_virtual_device,
            keyboard::{ModifierMasks, VirtualKeymap, read_keymap_text},
            keymap_loans::{for_each_focused_wl_keyboard, send_modifiers},
        },
    },
    keyboard::lua::KeyEvent,
    lua::api::input::events::InputEventCommon,
};

const XKB_KEYCODE_OFFSET: u32 = 8;

impl Hazel {
    pub fn set_virtual_keymap(&mut self, id: u64, fd: OwnedFd, size: u32) {
        let compiled = read_keymap_text(fd, size).map(VirtualKeymap::compile);
        let Ok(Some(mut keymap)) = compiled else {
            warn!("Virtual keyboard {id} sent a keymap that cannot be loaded");
            return;
        };
        let Some(keyboard) = self.compositor.virtual_devices.keyboard_mut(id) else { return };
        if let Some(previous) = keyboard.keymap.take() {
            keymap.keep_holding_keys_of(previous);
        }
        keyboard.keymap = Some(keymap);
    }

    pub fn virtual_keymap_mut(&mut self, id: u64) -> Option<&mut VirtualKeymap> {
        self.compositor.virtual_devices.keyboard_mut(id)?.keymap.as_mut()
    }

    pub fn on_virtual_modifiers(&mut self, id: u64, masks: ModifierMasks) {
        let Some(keymap) = self.virtual_keymap_mut(id) else { return };
        keymap.set_modifiers(masks);
        if let Some(seat_keyboard) = self.seat_keyboard_of_virtual_device(id) {
            self.send_as_virtual_keyboard(id, &seat_keyboard, |_| {});
        }
    }

    pub fn on_virtual_key(&mut self, id: u64, evdev_code: u32, state: KeyState) {
        if !self.compositor.virtual_devices.is_allowed(id) {
            return;
        }
        let Some(keycode) = evdev_code.checked_add(XKB_KEYCODE_OFFSET).map(Keycode::new) else { return };
        if self.virtual_keymap_mut(id).is_some_and(|keymap| keymap.change_key(keycode, state)) {
            self.deliver_virtual_key(id, keycode, state);
        }
    }

    pub fn release_keys_of_virtual_keyboard(&mut self, id: u64) {
        while let Some(keycode) = self.virtual_keymap_mut(id).and_then(VirtualKeymap::release_last_held_key) {
            self.deliver_virtual_key(id, keycode, KeyState::Released);
        }
    }

    fn seat_keyboard_of_virtual_device(&self, id: u64) -> Option<KeyboardHandle<Self>> {
        if !self.compositor.virtual_devices.is_allowed(id) {
            return None;
        }
        self.compositor.get_keyboard_handle(&backend_id_of_virtual_device(id)).map(|(_, keyboard)| keyboard)
    }

    fn deliver_virtual_key(&mut self, id: u64, keycode: Keycode, state: KeyState) {
        let Some(seat_keyboard) = self.seat_keyboard_of_virtual_device(id) else { return };
        self.notify_idle_activity();
        let device = self.compositor.input_device_with_backend_id(&backend_id_of_virtual_device(id)).map(|device| device.id);
        let Some(keymap) = self.compositor.virtual_devices.keyboard_mut(id).and_then(|keyboard| keyboard.keymap.as_ref()) else { return };
        let decoded = keymap.decode(keycode);
        let event = KeyEvent {
            common: InputEventCommon::new(device, keymap.modifiers()),
            keyboard: seat_keyboard.clone(),
            keycode,
            keysym: decoded.keysym,
            keysyms: decoded.keysyms,
            raw_keysym: decoded.raw_keysym,
            state,
            serial: SERIAL_COUNTER.next_serial(),
            time: self.compositor.presentation_clock.now().as_millis(),
            shortcuts_inhibited: self.compositor.shortcuts_inhibited(&seat_keyboard),
        };
        if self.offer_key_to_lua(&event) {
            self.send_as_virtual_keyboard(id, &seat_keyboard, |wl_keyboard| {
                wl_keyboard.key(event.serial.into(), event.time, keycode.raw() - XKB_KEYCODE_OFFSET, state.into());
            });
        }
    }

    fn send_as_virtual_keyboard(&mut self, id: u64, seat_keyboard: &KeyboardHandle<Self>, send: impl Fn(&WlKeyboard)) {
        let devices = &mut self.compositor.virtual_devices;
        let Some(keymap) = devices.devices.get(&id).and_then(|device| device.input.keymap()) else { return };
        for_each_focused_wl_keyboard(seat_keyboard, |wl_keyboard| {
            devices.keymap_loans.lend(wl_keyboard, seat_keyboard, id, keymap);
            send_modifiers(keymap.modifiers(), wl_keyboard);
            send(wl_keyboard);
        });
    }
}
