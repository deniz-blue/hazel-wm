use std::fmt::Display;

use mlua::{FromLua, IntoLua, MetaMethod, UserData};
use smithay::utils::{Coordinate, Logical, Point};

use super::{LuaRect, lua_number, number_of, rect::is_rect};
use crate::lua::{
    api::{metamethods::add_display_as_text, unknown_fields::add_unknown_field_errors},
    typedefs::typed_registration::{TypedFields, TypedMethods},
};

pub struct LuaPoint(pub Point<f64, Logical>);

impl LuaPoint {
    pub fn of<N: Coordinate, Kind>(point: Point<N, Kind>) -> Self {
        LuaPoint(Point::new(point.x.to_f64(), point.y.to_f64()))
    }

    pub fn create_ctor(lua: &mlua::Lua) -> mlua::Result<mlua::Function> {
        lua.create_function(|lua, args: mlua::MultiValue| {
            let mut args = args.into_iter();
            let first = args.next();
            let second = args.next();
            match (first.as_ref().and_then(number_of), second.as_ref().and_then(number_of)) {
                (Some(x), Some(y)) => Ok(LuaPoint(Point::new(x, y))),
                _ => Self::from_lua(first.unwrap_or(mlua::Nil), lua),
            }
        })
    }
}

impl UserData for LuaPoint {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("x: number", |_, this| Ok(lua_number(this.0.x)));
        fields.add_typed_field("y: number", |_, this| Ok(lua_number(this.0.y)));
    }
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Point");
        add_display_as_text(methods);

        methods.add_typed_method_mut("add(other: Point) # Moves this point by `other` in place.", |_, this, other: Self| {
            this.0 += other.0;
            Ok(())
        });

        methods.add_typed_operator(MetaMethod::Add, ["add(other: Point): Point", "add(rect: Rect): Rect"], |lua, (a, b): (mlua::Value, mlua::Value)| {
            if is_rect(&b)? {
                let offset = LuaPoint::from_lua(a, lua)?.0;
                return LuaRect::from_lua(b, lua)?.moved_by(offset)?.into_lua(lua);
            }
            Self(Self::from_lua(a, lua)?.0 + Self::from_lua(b, lua)?.0).into_lua(lua)
        });
        methods.add_typed_operator(MetaMethod::Sub, "sub(other: Point): Point", |_, (a, b): (Self, Self)| Ok(Self(a.0 - b.0)));

        methods.add_typed_operator(MetaMethod::Mul, ["mul(factor: number): Point", "mul(other: Point): Point"], |lua, (a, b): (mlua::Value, mlua::Value)| {
            let scaled = |point: mlua::Value, factor: f64| -> mlua::Result<mlua::Value> {
                let point = Self::from_lua(point, lua)?.0;
                LuaPoint(Point::new(point.x * factor, point.y * factor)).into_lua(lua)
            };
            match (number_of(&a), number_of(&b)) {
                (Some(factor), _) => scaled(b, factor),
                (_, Some(factor)) => scaled(a, factor),
                _ => {
                    let (a, b) = (Self::from_lua(a, lua)?.0, Self::from_lua(b, lua)?.0);
                    Self(Point::new(a.x * b.x, a.y * b.y)).into_lua(lua)
                }
            }
        });
    }
}

impl Display for LuaPoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Point {{ x: {}, y: {} }}", self.0.x, self.0.y)
    }
}

impl FromLua for LuaPoint {
    fn from_lua(value: mlua::Value, _: &mlua::Lua) -> mlua::Result<Self> {
        if let mlua::Value::UserData(ud) = &value
            && let Ok(point) = ud.borrow::<LuaPoint>()
        {
            return Ok(LuaPoint(point.0));
        }
        let mlua::Value::Table(table) = value else {
            return Err(mlua::Error::FromLuaConversionError {
                from: value.type_name(),
                to: "Point".to_owned(),
                message: Some("expected a Point or a table".to_string()),
            });
        };

        Ok(LuaPoint(Point::new(table.get("x").or(table.get(1))?, table.get("y").or(table.get(2))?)))
    }
}

impl<N: Coordinate, Kind> From<Point<N, Kind>> for LuaPoint {
    fn from(point: Point<N, Kind>) -> Self {
        LuaPoint::of(point)
    }
}
