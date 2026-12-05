pub mod keysym;
pub mod shortcuts;

use mlua::{MetaMethod, UserData, Value};
use smithay::{
    backend::input::{KeyState, Keycode},
    input::keyboard::{KeyboardHandle, Keysym, ModifiersState, xkb::keysym_get_name},
    utils::Serial,
};

use crate::{
    core::{GlobalHazel, Hazel},
    keyboard::lua::keysym::LuaKeysym,
    lua::{
        api::{
            input::{
                events::{InputEvent, InputEventCommon, add_input_event_fields, add_input_event_methods},
                seats::{Seat as LuaSeat, seat_name_or_none},
            },
            metamethods::add_text_metamethods,
            name_set::{add_set_fields, add_set_methods},
            unknown_fields::{add_unknown_field_errors, unknown_field_error},
        },
        typedefs::typed_registration::{TypedFields, TypedMethods},
    },
};

const LOWEST_XKB_KEYCODE: u32 = 8;
const HIGHEST_XKB_KEYCODE: u32 = 0x2ff + LOWEST_XKB_KEYCODE;

pub struct Keyboard(pub KeyboardHandle<Hazel>);

impl Keyboard {
    fn pressed(&self, hazel: &Hazel) -> KeysymSet {
        let mut held: Vec<(Keycode, Vec<Keysym>)> = self.0.with_pressed_keysyms(|keys| keys.iter().map(|key| (key.raw_code(), key.raw_syms())).collect());
        if let Some(seat) = hazel.compositor.seat_of_keyboard(&self.0) {
            for virtual_keymap in hazel.compositor.virtual_devices.allowed_keyboards_on(&hazel.compositor.input_devices, seat.name()) {
                held.extend(virtual_keymap.held_keys_without_modifiers().map(|(keycode, keysyms)| (keycode, keysyms.to_vec())));
            }
        }
        held.sort_by_key(|(keycode, _)| keycode.raw());
        let mut keysyms: Vec<Keysym> = vec![];
        for keysym in held.into_iter().flat_map(|(_, keysyms)| keysyms) {
            if !keysyms.contains(&keysym) {
                keysyms.push(keysym);
            }
        }
        KeysymSet(keysyms)
    }

    fn send(&self, keysym: LuaKeysym, states: &[KeyState]) -> mlua::Result<()> {
        GlobalHazel::try_with(|hazel| {
            let keycode = self.0.with_xkb_state(hazel, |context| {
                let xkb = context.xkb().lock().unwrap();
                let layout = xkb.active_layout();
                (LOWEST_XKB_KEYCODE..=HIGHEST_XKB_KEYCODE)
                    .map(Keycode::new)
                    .find(|&keycode| xkb.raw_syms_for_key_in_layout(keycode, layout).contains(&keysym.0))
            });
            let keycode = keycode.ok_or_else(|| {
                mlua::Error::external(format!("no key gives {} without modifiers in this keyboard's current layout", keysym_get_name(keysym.0)))
            })?;
            for &state in states {
                let time = hazel.compositor.presentation_clock.now().as_millis();
                hazel.press_key(&self.0, None, keycode, state, time).map_err(|e| mlua::Error::external(e.to_string()))?;
            }
            Ok(())
        })
    }
}

impl UserData for Keyboard {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("seat: Seat?", |_, this| GlobalHazel::try_with(|hazel| Ok(hazel.compositor.seat_of_keyboard(&this.0).map(LuaSeat))));
        fields.add_typed_field("modifiers: Modifiers # held now", |_, this| {
            GlobalHazel::try_with(|hazel| Ok(Modifiers::held(hazel.compositor.modifiers_held_on(&this.0))))
        });
        fields.add_typed_field("locks: LockKeys # on now", |_, this| Ok(LockKeys::on(this.0.modifier_state())));
        fields.add_typed_field("pressed: KeysymSet # the keys held now, as their keysyms without modifiers", |_, this| {
            GlobalHazel::try_with(|hazel| Ok(this.pressed(hazel)))
        });
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Keyboard");
        add_text_metamethods(methods, |_, this| Ok(format!("Keyboard({})", seat_name_or_none(|compositor| compositor.seat_of_keyboard(&this.0)))));
        methods.add_typed_method("press(key: Keysym) # through the key that gives it without modifiers in the current layout", |_, this, keysym: LuaKeysym| {
            this.send(keysym, &[KeyState::Pressed])
        });
        methods.add_typed_method("release(key: Keysym)", |_, this, keysym: LuaKeysym| this.send(keysym, &[KeyState::Released]));
        methods.add_typed_method("tap(key: Keysym) # a press and then a release", |_, this, keysym: LuaKeysym| {
            this.send(keysym, &[KeyState::Pressed, KeyState::Released])
        });
    }
}

#[derive(Clone)]
pub struct KeysymSet(Vec<Keysym>);

impl UserData for KeysymSet {
    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_set_methods(methods, "Keysym", |this| this.0.iter().map(|keysym| LuaKeysym(*keysym)).collect());
        methods.add_meta_method(MetaMethod::Index, |_, this, key: Value| match &key {
            Value::String(name) => Ok(this.0.contains(&LuaKeysym::named(&name.to_str()?)?.0)),
            _ => Err(unknown_field_error("KeysymSet", &key)),
        });
    }
}

#[derive(Clone, Debug)]
pub struct KeyEvent {
    pub common: InputEventCommon,
    pub keyboard: KeyboardHandle<Hazel>,
    pub keycode: Keycode,
    pub keysym: Keysym,
    pub keysyms: Vec<Keysym>,
    pub raw_keysym: Keysym,
    pub state: KeyState,
    pub serial: Serial,
    pub time: u32,
    pub shortcuts_inhibited: bool,
}

impl KeyEvent {
    pub const EVENT_NAME: &str = "key";
}

impl InputEvent for KeyEvent {
    const TYPE_NAME: &'static str = "KeyEvent";

    fn common(&self) -> &InputEventCommon {
        &self.common
    }

    fn summary(&self) -> String {
        format!("{} {}", press_state_name(self.state == KeyState::Pressed), keysym_get_name(self.keysym))
    }
}

impl UserData for KeyEvent {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("keyboard: Keyboard", |_, this| Ok(Keyboard(this.keyboard.clone())));
        fields.add_typed_field("shortcuts_inhibited: boolean", |_, this| Ok(this.shortcuts_inhibited));
        fields.add_typed_field("pressed: boolean", |_, this| Ok(this.state == KeyState::Pressed));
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

pub const fn press_state_name(pressed: bool) -> &'static str {
    if pressed { "pressed" } else { "released" }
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
            let mut held = vec![];
            for name in names.iter() {
                let Some(known) = MODIFIER_NAMES.into_iter().find(|known| known == name) else {
                    return Err(mlua::Error::external(format!("Modifiers takes shift, ctrl, alt, super and altgr, got {name:?}")));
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

#[cfg(test)]
mod tests {
    use smithay::input::keyboard::keysyms;

    use super::*;
    use crate::keyboard::lua::keysym::LuaKeys;

    #[test]
    fn held_keys_answer_by_keysym_and_by_name() {
        let lua = mlua::Lua::new();
        lua.globals().set("Key", LuaKeys).unwrap();
        lua.globals().set("held", KeysymSet(vec![Keysym::new(keysyms::KEY_w), Keysym::new(keysyms::KEY_Shift_L)])).unwrap();
        let (by_value, by_name, field, missing, listed): (bool, bool, bool, bool, String) = lua
            .load(
                r#"return held:has(Key.w), held:has("Shift_L"), held.w, held.Escape,
                tostring(held:to_list()[1]) .. "," .. tostring(held:to_list()[2])"#,
            )
            .eval()
            .unwrap();
        assert_eq!((by_value, by_name, field, missing, listed.as_str()), (true, true, true, false, "w,Shift_L"));
        let error = lua.load("return held.not_a_key").exec().unwrap_err().to_string();
        assert!(error.contains("\"not_a_key\" is not a key"), "{error}");
    }
}
