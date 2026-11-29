use crate::lua::api::field_setter::add_field_setter;
use crate::lua::api::unknown_fields::add_unknown_field_errors;
use std::{cell::RefCell, rc::Rc};

use mlua::UserData;
use smithay::{
    backend::input::{KeyState, Keycode},
    input::keyboard::{KeyboardHandle, Keysym, ModifiersState, XkbConfig},
    utils::Serial,
};

use crate::{
    core::{GlobalHazel, Hazel, locking::LockRecovering},
    lua::{
        api::{wm_input_seats::Seat as LuaSeat, wm_input_sym::LuaKeysym},
        typedefs::typed_registration::{TypedFields, TypedMethods},
    },
};

const EVDEV_TO_XKB_KEYCODE_OFFSET: u32 = 8;

pub struct Keyboard(pub KeyboardHandle<Hazel>);

fn repeat_setting(name: &str, value: i32) -> mlua::Result<i32> {
    if value < 0 {
        return Err(mlua::Error::external(format!("{name} must not be negative, got {value}")));
    }
    Ok(value)
}

impl UserData for Keyboard {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("layout: string", |_, this| {
            GlobalHazel::try_with(|hazel| {
                Ok(this.0.with_xkb_state(hazel, |k| {
                    let state = k.xkb().lock_recovering();
                    state.layout_name(state.active_layout()).to_owned()
                }))
            })
        });
        add_field_setter(fields, "layout", |_, this, keymap: String| {
            if keymap.contains('\0') {
                return Err(mlua::Error::external("a keymap name cannot contain a NUL byte"));
            }
            GlobalHazel::try_with(|hazel| {
                this.0
                    .set_xkb_config(hazel, XkbConfig { layout: &keymap, ..XkbConfig::default() })
                    .map_err(|e| mlua::Error::external(format!("the keyboard layout {keymap:?} could not be set: {e}")))
            })
        });
        fields.add_typed_field("repeat_rate: integer", |_, _| GlobalHazel::try_with(|hazel| Ok(hazel.compositor.key_repeat.rate)));
        add_field_setter(fields, "repeat_rate", |_, _, rate: i32| {
            let rate = repeat_setting("repeat_rate", rate)?;
            GlobalHazel::try_with(|hazel| {
                hazel.set_key_repeat(rate, hazel.compositor.key_repeat.delay);
                Ok(())
            })
        });
        fields.add_typed_field("repeat_delay: integer", |_, _| GlobalHazel::try_with(|hazel| Ok(hazel.compositor.key_repeat.delay)));
        add_field_setter(fields, "repeat_delay", |_, _, delay: i32| {
            let delay = repeat_setting("repeat_delay", delay)?;
            GlobalHazel::try_with(|hazel| {
                hazel.set_key_repeat(hazel.compositor.key_repeat.rate, delay);
                Ok(())
            })
        });
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Keyboard");
        methods.add_typed_method("seat(): Seat?", |_, this, _: ()| {
            GlobalHazel::try_with(|hazel| {
                Ok(hazel
                    .compositor
                    .seats
                    .values()
                    .find(|seat| seat.get_keyboard().map(|k| k == this.0).unwrap_or(false))
                    .map(|s| LuaSeat(s.clone())))
            })
        });

        methods.add_typed_method("key(evdev_code: integer, state: PressState) # evdev_code is a linux/input-event-codes.h value, e.g. 30 for A", |_, this, (evdev_code, state): (u32, String)| {
            let state = match state.as_str() {
                "pressed" | "Pressed" => KeyState::Pressed,
                "released" | "Released" => KeyState::Released,
                other => {
                    return Err(mlua::Error::external(format!(
                        "key state must be \"pressed\" or \"released\", got {other:?}"
                    )));
                }
            };
            GlobalHazel::try_with(|hazel| {
                hazel
                    .press_key(&this.0, Keycode::new(evdev_code + EVDEV_TO_XKB_KEYCODE_OFFSET), state, 0)
                    .map_err(|e| mlua::Error::external(e.to_string()))
            })
        });

    }
}

#[derive(Clone, Debug)]
pub struct KeyEvent {
    pub keyboard: KeyboardHandle<Hazel>,
    pub keycode: Keycode,
    pub keysym: Keysym,
    pub keysyms: Vec<Keysym>,
    pub raw_keysym: Keysym,
    pub modifiers: ModifiersState,
    pub state: KeyState,
    pub serial: Serial,
    pub time: u32,
    pub default_prevented: Rc<RefCell<bool>>,
    pub shortcuts_inhibited: bool,
}

impl KeyEvent {
    pub fn name() -> String {
        String::from("key")
    }

    pub fn prevent_default(&self) {
        self.default_prevented.replace(true);
    }

    pub fn is_default_prevented(&self) -> bool {
        *self.default_prevented.borrow()
    }
}

impl UserData for KeyEvent {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("keyboard: Keyboard", |_, this| Ok(Keyboard(this.keyboard.clone())));
        fields.add_typed_field("shortcuts_inhibited: boolean", |_, this| Ok(this.shortcuts_inhibited));
        fields.add_typed_field("state: \"Pressed\"|\"Released\"", |_, this| Ok(format!("{:?}", this.state)));
        fields.add_typed_field("serial: integer", |_, this| Ok(Into::<u32>::into(this.serial)));
        fields.add_typed_field("time: integer", |_, this| Ok(this.time));
        fields.add_typed_field("keycode: integer", |_, this| Ok(this.keycode.raw()));
        fields.add_typed_field("key: Keysym", |_, this| Ok(LuaKeysym(this.keysym)));
        fields.add_typed_field("raw_key: Keysym", |_, this| Ok(LuaKeysym(this.raw_keysym)));
        fields.add_typed_field("keys: Keysym[]", |_, this| Ok(this.keysyms.iter().map(|ks| LuaKeysym(*ks)).collect::<Vec<_>>()));
        fields.add_typed_field("modifiers: Modifiers", |_, this| Ok(Modifiers(this.modifiers)));
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "KeyEvent");
        methods.add_typed_method("prevent_default()", |_, this, ()| {
            this.default_prevented.replace(true);
            Ok(())
        });
    }
}

pub struct Modifiers(pub ModifiersState);

impl UserData for Modifiers {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("shift: boolean", |_, this| Ok(this.0.shift));
        fields.add_typed_field("ctrl: boolean", |_, this| Ok(this.0.ctrl));
        fields.add_typed_field("alt: boolean", |_, this| Ok(this.0.alt));
        fields.add_typed_field("super: boolean", |_, this| Ok(this.0.logo));
        fields.add_typed_field("caps_lock: boolean", |_, this| Ok(this.0.caps_lock));
        fields.add_typed_field("num_lock: boolean", |_, this| Ok(this.0.num_lock));
        fields.add_typed_field("altgr: boolean", |_, this| Ok(this.0.iso_level3_shift));
    }

    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Modifiers");
    }
}
