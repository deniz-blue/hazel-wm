use std::error::Error as StdError;

use smithay::{
    backend::input::{Device, Event, InputBackend, InputTime, KeyState, KeyboardKeyEvent, Keycode},
    input::keyboard::{FilterResult, KeyboardHandle, Keysym, keysyms},
    utils::SERIAL_COUNTER,
};
use tracing::{error, info, warn};

use crate::{compositor::Hazel, input::lua::events::InputEventCommon, keyboard::lua::KeyEvent};

impl Hazel {
    pub fn on_keyboard_key<B: InputBackend>(&mut self, event: &B::KeyboardKeyEvent) -> std::result::Result<(), Box<dyn StdError>> {
        let device_id = event.device().id();
        let Some((seat, keyboard)) = self.compositor.get_keyboard_handle(&device_id) else {
            warn!("Keyboard event from device {device_id} that no seat has");
            return Ok(());
        };
        let device_keyboard =
            self.compositor.input_device_with_backend_id(&device_id).and_then(|device| device.applied.as_ref()).and_then(|settings| settings.keyboard.clone());
        if let Some(device_keyboard) = device_keyboard {
            self.configure_seat_keyboard(seat.name(), &device_keyboard);
        }

        self.press_key(&keyboard, Some(device_id), event.key_code(), event.state(), event.time())
    }

    pub fn press_key(
        &mut self,
        keyboard: &KeyboardHandle<Self>,
        device: Option<String>,
        keycode: Keycode,
        state: KeyState,
        time: InputTime,
    ) -> std::result::Result<(), Box<dyn StdError>> {
        self.notify_idle_activity();
        let serial = SERIAL_COUNTER.next_serial();
        let device = device.and_then(|backend_id| self.compositor.input_device_with_backend_id(&backend_id)).map(|device| device.id);
        let keyboard = keyboard.clone();
        let event_keyboard = keyboard.clone();

        self.return_keymaps_to_focused_app(&keyboard);
        keyboard.clone().input::<(), _>(self, keycode, state, serial, time, move |hazel, modifiers, kh| {
            let event = KeyEvent {
                common: InputEventCommon::new(device, *modifiers),
                keyboard,
                keycode,
                keysym: kh.modified_sym(),
                keysyms: kh.modified_syms(),
                raw_keysym: kh.raw_latin_sym_or_raw_current_sym().unwrap_or_else(|| kh.modified_sym()),
                state,
                serial,
                time,
                shortcuts_inhibited: hazel.compositor.shortcuts_inhibited(&event_keyboard),
            };

            if state == KeyState::Pressed {
                hazel.switch_vt_for_keysym(event.keysym);
            }
            if hazel.offer_key_to_lua(&event) { FilterResult::Forward } else { FilterResult::Intercept(()) }
        });

        Ok(())
    }

    fn switch_vt_for_keysym(&mut self, keysym: Keysym) {
        if (keysyms::KEY_XF86Switch_VT_1..=keysyms::KEY_XF86Switch_VT_12).contains(&keysym.raw()) {
            let vt = keysym.raw() - keysyms::KEY_XF86Switch_VT_1 + 1;
            info!("Switching to VT {vt}");
            if let Err(e) = self.backend.switch_vt(vt) {
                error!("Failed to switch VT: {e}");
            }
        }
    }

    pub fn offer_key_to_lua(&mut self, event: &KeyEvent) -> bool {
        if let Err(e) = self.wm().input.events.emit(KeyEvent::EVENT_NAME, event.clone()) {
            error!("Key event could not reach Lua: {e}");
        }

        let prevented = event.common.default_action.is_prevented();
        if prevented {
            info!("Default prevented for key event: {:?}", event.keycode);
        }
        !prevented
    }
}
