use std::fmt::Display;

use mlua::{FromLua, MetaMethod, UserData};
use smithay::utils::{Coordinate, Logical, Size};

use super::{lua_number, number_of, scalar_operands};
use crate::lua::{
    typedefs::typed_registration::{TypedFields, TypedMethods},
    userdata::{metamethods::add_display_as_text, unknown_fields::add_unknown_field_errors},
};

pub struct LuaSize(pub Size<f64, Logical>);

impl LuaSize {
    pub fn new(width: f64, height: f64) -> mlua::Result<Self> {
        if !(width >= 0.0 && height >= 0.0) {
            return Err(mlua::Error::external("a size cannot be negative or NaN"));
        }
        Ok(Self(Size::new(width, height)))
    }

    pub fn of<N: Coordinate, Kind>(size: Size<N, Kind>) -> Self {
        Self(Size::new(size.w.to_f64(), size.h.to_f64()))
    }

    pub fn rounded<Kind>(&self) -> Size<i32, Kind> {
        Size::new(self.0.w.round() as i32, self.0.h.round() as i32)
    }

    fn scaled_by(&self, factor: f64) -> mlua::Result<Self> {
        Self::new(self.0.w * factor, self.0.h * factor)
    }

    pub fn create_ctor(lua: &mlua::Lua) -> mlua::Result<mlua::Function> {
        lua.create_function(|lua, args: mlua::MultiValue| {
            let mut args = args.into_iter();
            let first = args.next();
            let second = args.next();
            match (first.as_ref().and_then(number_of), second.as_ref().and_then(number_of)) {
                (Some(width), Some(height)) => Self::new(width, height),
                _ => Self::from_lua(first.unwrap_or(mlua::Nil), lua),
            }
        })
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

        methods.add_typed_operator(MetaMethod::Add, "add(other: Size): Size", |_, (a, b): (Self, Self)| Self::new(a.0.w + b.0.w, a.0.h + b.0.h));
        methods.add_typed_operator(MetaMethod::Sub, "sub(other: Size): Size", |_, (a, b): (Self, Self)| Self::new(a.0.w - b.0.w, a.0.h - b.0.h));
        methods.add_typed_operator(MetaMethod::Mul, "mul(factor: number): Size", |lua, (a, b): (mlua::Value, mlua::Value)| {
            let (size, factor) = scalar_operands(a, b).map_err(|_| mlua::Error::external("a size is multiplied by a number"))?;
            Self::from_lua(size, lua)?.scaled_by(factor)
        });
        methods.add_typed_operator(MetaMethod::Div, "div(divisor: number): Size", |_, (size, divisor): (Self, f64)| size.scaled_by(1.0 / divisor));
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
            && let Ok(size) = ud.borrow::<Self>()
        {
            return Ok(Self(size.0));
        }
        let mlua::Value::Table(table) = value else {
            return Err(mlua::Error::FromLuaConversionError {
                from: value.type_name(),
                to: "Size".to_owned(),
                message: Some("expected a Size or a table".to_string()),
            });
        };
        Self::new(table.get("width").or_else(|_| table.get(1))?, table.get("height").or_else(|_| table.get(2))?)
    }
}

impl<N: Coordinate, Kind> From<Size<N, Kind>> for LuaSize {
    fn from(size: Size<N, Kind>) -> Self {
        Self::of(size)
    }
}
