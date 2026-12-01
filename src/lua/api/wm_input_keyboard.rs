use crate::lua::api::wm_input_events::{InputEvent, PreventableDefault, add_input_event_fields, add_input_event_methods};
use crate::lua::api::unknown_fields::add_unknown_field_errors;
use crate::lua::api::name_set::{add_set_fields, add_set_methods};

use mlua::UserData;
use smithay::{
    backend::input::{KeyState, Keycode},
    input::keyboard::{KeyboardHandle, Keysym, ModifiersState},
    utils::Serial,
};

use crate::{
    core::{GlobalHazel, Hazel},
    lua::{
        api::{wm_input_seats::Seat as LuaSeat, wm_input_sym::LuaKeysym},
        typedefs::typed_registration::{TypedFields, TypedMethods},
    },
};

const EVDEV_TO_XKB_KEYCODE_OFFSET: u32 = 8;

pub struct Keyboard(pub KeyboardHandle<Hazel>);

impl UserData for Keyboard {
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Keyboard");
        methods.add_typed_method("seat(): Seat?", |_, this, (): ()| {
            GlobalHazel::try_with(|hazel| {
                Ok(hazel
                    .compositor
                    .seats
                    .values()
                    .find(|seat| seat.get_keyboard().is_some_and(|k| k == this.0))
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
                    .press_key(&this.0, None, Keycode::new(evdev_code + EVDEV_TO_XKB_KEYCODE_OFFSET), state, 0)
                    .map_err(|e| mlua::Error::external(e.to_string()))
            })
        });

    }
}

#[derive(Clone, Debug)]
pub struct KeyEvent {
    pub device: Option<String>,
    pub keyboard: KeyboardHandle<Hazel>,
    pub keycode: Keycode,
    pub keysym: Keysym,
    pub keysyms: Vec<Keysym>,
    pub raw_keysym: Keysym,
    pub modifiers: ModifiersState,
    pub state: KeyState,
    pub serial: Serial,
    pub time: u32,
    pub default_action: PreventableDefault,
    pub shortcuts_inhibited: bool,
}

impl KeyEvent {
    pub const EVENT_NAME: &str = "key";
}

impl InputEvent for KeyEvent {
    const TYPE_NAME: &'static str = "KeyEvent";

    fn modifiers(&self) -> ModifiersState {
        self.modifiers
    }

    fn default_action(&self) -> &PreventableDefault {
        &self.default_action
    }

    fn device_id(&self) -> Option<&str> {
        self.device.as_deref()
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
        add_input_event_fields(fields);
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_input_event_methods(methods);
    }
}

pub const MODIFIER_NAMES: [&str; 5] = ["shift", "ctrl", "alt", "super", "altgr"];
pub const MODIFIERS_CONSTRUCTORS: &[&str] = &["(...: ModifierName): Modifiers"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Modifiers(Vec<&'static str>);

impl Modifiers {
    pub fn held(state: ModifiersState) -> Self {
        let held = [state.shift, state.ctrl, state.alt, state.logo, state.iso_level3_shift];
        Self(MODIFIER_NAMES.into_iter().zip(held).filter(|(_, held)| *held).map(|(name, _)| name).collect())
    }

    pub fn create_constructor(lua: &mlua::Lua) -> mlua::Result<mlua::Function> {
        lua.create_function(|_, names: mlua::Variadic<String>| {
            let mut held = Vec::new();
            for name in names.iter() {
                let Some(known) = MODIFIER_NAMES.into_iter().find(|known| known == name) else {
                    return Err(mlua::Error::external(format!(
                        "Modifiers takes shift, ctrl, alt, super and altgr, got {name:?}"
                    )));
                };
                held.push(known);
            }
            Ok(Self(MODIFIER_NAMES.into_iter().filter(|name| held.contains(name)).collect()))
        })
    }

    fn has(&self, name: &str) -> bool {
        self.0.contains(&name)
    }
}

impl UserData for Modifiers {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        add_set_fields(fields, MODIFIER_NAMES, Self::has);
    }

    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Modifiers");
        add_set_methods(methods, "ModifierName", |this| this.0.iter().map(|name| (*name).to_owned()).collect());
    }
}

pub const LOCK_KEY_NAMES: [&str; 2] = ["caps_lock", "num_lock"];

pub struct LockKeys(Vec<&'static str>);

impl LockKeys {
    pub fn on(state: ModifiersState) -> Self {
        let on = [state.caps_lock, state.num_lock];
        Self(LOCK_KEY_NAMES.into_iter().zip(on).filter(|(_, on)| *on).map(|(name, _)| name).collect())
    }

    fn has(&self, name: &str) -> bool {
        self.0.contains(&name)
    }
}

impl UserData for LockKeys {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        add_set_fields(fields, LOCK_KEY_NAMES, Self::has);
    }

    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "LockKeys");
        add_set_methods(methods, "LockKeyName", |this| this.0.iter().map(|name| (*name).to_owned()).collect());
    }
}
