use crate::lua::api::unknown_fields::add_unknown_field_errors;
use crate::lua::api::metamethods::add_concat_as_text;
use mlua::{MetaMethod, UserData, Value};
use smithay::input::keyboard::{
    Keysym,
    xkb::{KEYSYM_CASE_INSENSITIVE, keysym_from_name, keysym_get_name},
};


#[derive(Clone, Copy, PartialEq, Eq)]
pub struct LuaKeysym(pub Keysym);

impl LuaKeysym {
    pub fn named(name: &str) -> mlua::Result<Self> {
        let keysym = keysym_from_name(name, KEYSYM_CASE_INSENSITIVE);
        if keysym.raw() == 0 {
            return Err(mlua::Error::external(format!("{name:?} is not a key; names are xkb keysym names such as Return, a or F1")));
        }
        Ok(Self(keysym))
    }
}

impl mlua::FromLua for LuaKeysym {
    fn from_lua(value: Value, _: &mlua::Lua) -> mlua::Result<Self> {
        match value {
            Value::UserData(data) => Ok(*data.borrow::<Self>()?),
            Value::String(name) => Self::named(&name.to_str()?),
            other => Err(mlua::Error::FromLuaConversionError {
                from: other.type_name(),
                to: "Keysym".to_owned(),
                message: Some("expected a Key.* value or a keysym name".to_owned()),
            }),
        }
    }
}

impl UserData for LuaKeysym {
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Keysym");
        add_concat_as_text(methods);

        methods.add_meta_method(MetaMethod::ToString, |_, this, (): ()| {
            Ok(keysym_get_name(this.0))
        });

        methods.add_meta_method(MetaMethod::Eq, |_, this, other: mlua::AnyUserData| {
            Ok(other.borrow::<Self>().is_ok_and(|other| this.0 == other.0))
        });
    }
}

#[derive(Clone)]
pub struct LuaMouseButton(pub u32);

// <linux/input-event-codes.h>.
const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const BTN_MIDDLE: u32 = 0x112;
const BTN_SIDE: u32 = 0x113;
const BTN_EXTRA: u32 = 0x114;
const BTN_FORWARD: u32 = 0x115;
const BTN_BACK: u32 = 0x116;

impl LuaMouseButton {
    pub fn name(&self) -> Option<String> {
        match self.0 {
            BTN_LEFT => Some(String::from("Left")),
            BTN_RIGHT => Some(String::from("Right")),
            BTN_MIDDLE => Some(String::from("Middle")),
            BTN_BACK | BTN_SIDE => Some(String::from("Back")),
            BTN_FORWARD | BTN_EXTRA => Some(String::from("Forward")),
            _ => None,
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Some(Self(match name {
            "Left" => BTN_LEFT,
            "Right" => BTN_RIGHT,
            "Middle" => BTN_MIDDLE,
            "Back" => BTN_BACK,
            "Forward" => BTN_FORWARD,
            _ => return None,
        }))
    }

    pub fn same_button(&self, other: &LuaMouseButton) -> bool {
        self.0 == other.0 || self.name().is_some_and(|name| other.name().as_ref() == Some(&name))
    }
}

pub const MOUSE_BUTTON_NAMES: [&str; 5] = ["Left", "Right", "Middle", "Back", "Forward"];

impl PartialEq for LuaMouseButton {
    fn eq(&self, other: &Self) -> bool {
        self.same_button(other)
    }
}

impl mlua::FromLua for LuaMouseButton {
    fn from_lua(value: Value, _: &mlua::Lua) -> mlua::Result<Self> {
        match value {
            Value::UserData(ud) => Ok(ud.borrow::<Self>()?.clone()),
            Value::Integer(code) => Ok(Self(code as u32)),
            other => Err(mlua::Error::FromLuaConversionError {
                from: other.type_name(),
                to: "MouseButton".to_owned(),
                message: Some("expected a Button.* value or a button code".to_owned()),
            }),
        }
    }
}

impl UserData for LuaMouseButton {
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "MouseButton");
        add_concat_as_text(methods);

        methods.add_meta_method(MetaMethod::Eq, |_, this, other: mlua::AnyUserData| {
            Ok(other.borrow::<Self>().is_ok_and(|other| this.same_button(&other)))
        });

        methods.add_meta_method(MetaMethod::ToString, |_, this, (): ()| {
            Ok(this
                .name()
                .unwrap_or_else(|| format!("Unknown({})", this.0)))
        });
    }
}

pub struct LuaKeys;

impl UserData for LuaKeys {
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::Index, |_, _, key: String| {
            LuaKeysym::named(&key).map_err(|_| mlua::Error::external(format!("Key has no field {key:?}; names are xkb keysym names such as Return, a or F1")))
        });
    }
}

pub struct LuaMouseButtons;

impl UserData for LuaMouseButtons {
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::Index, |_, _, key: String| {
            LuaMouseButton::named(&key).ok_or_else(|| mlua::Error::external(format!("Button has no field {key:?}; it has Left, Right, Middle, Back and Forward")))
        });
    }
}
