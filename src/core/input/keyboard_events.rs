use smithay::{
    backend::input::{Device, Event, InputBackend, KeyState, KeyboardKeyEvent, Keycode},
    input::keyboard::{FilterResult, KeyboardHandle, keysyms},
    utils::SERIAL_COUNTER,
};
use std::error::Error as StdError;
use tracing::{error, info, warn};

use crate::{
    core::Hazel,
    lua::api::{wm_input_events::PreventableDefault, wm_input_keyboard::KeyEvent},
};

impl Hazel {
    pub fn on_keyboard_key<B: InputBackend>(
        &mut self,
        event: &B::KeyboardKeyEvent,
    ) -> std::result::Result<(), Box<dyn StdError>> {
        let device_id = event.device().id();
        let Some((seat, keyboard)) = self.compositor.get_keyboard_handle(&device_id) else {
            warn!("Keyboard event from device {device_id} that no seat has");
            return Ok(());
        };
        let device_keyboard = self
            .compositor
            .input_device(&device_id)
            .and_then(|device| device.applied.as_ref())
            .and_then(|settings| settings.keyboard.clone());
        if let Some(device_keyboard) = device_keyboard {
            self.configure_seat_keyboard(seat.name(), &device_keyboard);
        }

        self.press_key(&keyboard, Some(device_id), event.key_code(), event.state(), event.time_msec())
    }

    pub fn press_key(
        &mut self,
        keyboard: &KeyboardHandle<Hazel>,
        device: Option<String>,
        keycode: Keycode,
        state: KeyState,
        time: u32,
    ) -> std::result::Result<(), Box<dyn StdError>> {
        self.notify_idle_activity();
        let serial = SERIAL_COUNTER.next_serial();
        let keyboard = keyboard.clone();
        let event_keyboard = keyboard.clone();

        keyboard.clone().input::<(), _>(
            self,
            keycode,
            state,
            serial,
            time,
            move |hazel, modifiers, kh| {
                let event = KeyEvent {
                    keyboard,
                    device,
                    keycode,
                    keysym: kh.modified_sym(),
                    keysyms: kh.modified_syms(),
                    raw_keysym: kh
                        .raw_latin_sym_or_raw_current_sym()
                        .unwrap_or_else(|| kh.modified_sym()),
                    modifiers: *modifiers,
                    state,
                    serial,
                    time,
                    default_action: PreventableDefault::default(),
                    shortcuts_inhibited: hazel.compositor.shortcuts_inhibited(&event_keyboard),
                };

                if (keysyms::KEY_XF86Switch_VT_1..=keysyms::KEY_XF86Switch_VT_12)
                    .contains(&event.keysym.raw())
                {
                    let vt = event.keysym.raw() - keysyms::KEY_XF86Switch_VT_1 + 1;
                    info!("Switching to VT {}", vt);
                    if let Err(e) = hazel.backend.switch_vt(vt) {
                        error!("Failed to switch VT: {e}");
                    }
                }

                if let Err(e) = hazel.wm().input.events.emit(KeyEvent::EVENT_NAME, event.clone()) {
                    error!("Key event could not reach Lua: {e}");
                }

                if event.default_action.is_prevented() {
                    info!("Default prevented for key event: {:?}", event.keycode);
                    FilterResult::Intercept(())
                } else {
                    FilterResult::Forward
                }
            },
        );

        Ok(())
    }
}
