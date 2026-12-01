use std::fmt::Display;

use mlua::{FromLua, UserData};
use smithay::utils::{Coordinate, Logical, Size};

use super::lua_number;
use crate::lua::{
    api::{metamethods::add_display_as_text, unknown_fields::add_unknown_field_errors},
    typedefs::typed_registration::TypedFields,
};

pub struct LuaSize(pub Size<f64, Logical>);

impl LuaSize {
    pub fn of<N: Coordinate, Kind>(size: Size<N, Kind>) -> Self {
        LuaSize(Size::new(size.w.to_f64(), size.h.to_f64()))
    }

    pub fn rounded<Kind>(&self) -> Size<i32, Kind> {
        Size::new(self.0.w.round() as i32, self.0.h.round() as i32)
    }
}

impl UserData for LuaSize {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("width: number", |_, this| Ok(lua_number(this.0.w)));
        fields.add_typed_field("height: number", |_, this| Ok(lua_number(this.0.h)));
    }
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Size");
        add_display_as_text(methods);
    }
}

impl Display for LuaSize {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Size {{ width: {}, height: {} }}", self.0.w, self.0.h)
    }
}

impl FromLua for LuaSize {
    fn from_lua(value: mlua::Value, _: &mlua::Lua) -> mlua::Result<Self> {
        if let mlua::Value::UserData(ud) = &value
            && let Ok(size) = ud.borrow::<LuaSize>()
        {
            return Ok(LuaSize(size.0));
        }
        let mlua::Value::Table(table) = value else {
            return Err(mlua::Error::FromLuaConversionError {
                from: value.type_name(),
                to: "Size".to_owned(),
                message: Some("expected a Size or a table".to_string()),
            });
        };

        let width: f64 = table.get("width").or(table.get(1))?;
        let height: f64 = table.get("height").or(table.get(2))?;
        if !(width >= 0.0 && height >= 0.0) {
            return Err(mlua::Error::external("a size cannot be negative or NaN"));
        }
        Ok(LuaSize(Size::new(width, height)))
    }
}

impl<N: Coordinate, Kind> From<Size<N, Kind>> for LuaSize {
    fn from(size: Size<N, Kind>) -> Self {
        LuaSize::of(size)
    }
}
