use mlua::{MetaMethod, UserData, Value};
use smithay::input::keyboard::{
    Keysym,
    xkb::{KEYSYM_CASE_INSENSITIVE, keysym_from_name, keysym_get_name},
};

use crate::lua::userdata::{metamethods::add_text_metamethods, unknown_fields::add_unknown_field_errors};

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
        add_text_metamethods(methods, |_, this| Ok(keysym_get_name(this.0)));

        methods.add_meta_method(MetaMethod::Eq, |_, this, other: mlua::AnyUserData| Ok(other.borrow::<Self>().is_ok_and(|other| this.0 == other.0)));
    }
}

pub struct LuaKeys;

impl UserData for LuaKeys {
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_text_metamethods(methods, |_, _| Ok("Key".to_owned()));
        methods.add_meta_method(MetaMethod::Index, |_, _, key: String| {
            LuaKeysym::named(&key).map_err(|_| mlua::Error::external(format!("Key has no field {key:?}; names are xkb keysym names such as Return, a or F1")))
        });
    }
}
