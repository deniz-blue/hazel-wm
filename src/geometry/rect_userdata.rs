use std::fmt::Display;

use mlua::{FromLua, IntoLua, MetaMethod, UserData};

use super::{
    LuaPoint, LuaRect, LuaSize, lua_number,
    rect::{SplitAxis, is_rect},
    scalar_operands,
};
use crate::{
    geometry::insets::LuaInsets,
    lua::{
        typedefs::typed_registration::{TypedFields, TypedMethods},
        userdata::{metamethods::add_display_as_text, unknown_fields::add_unknown_field_errors},
    },
};

impl LuaRect {
    pub fn create_ctor(lua: &mlua::Lua) -> mlua::Result<mlua::Function> {
        lua.create_function(move |lua, args: mlua::MultiValue| match args.len() {
            4 => Self::from_table(&lua.create_sequence_from(args)?),
            2 => {
                let mut args = args.into_iter();
                let position = LuaPoint::from_lua(args.next().unwrap_or(mlua::Nil), lua)?.0;
                let size = LuaSize::from_lua(args.next().unwrap_or(mlua::Nil), lua)?.0;
                Self::from_extents(position.x, position.y, size.w, size.h)
            }
            1 => Self::from_lua(args.into_iter().next().unwrap_or(mlua::Nil), lua),
            _ => Err(mlua::Error::FromLuaConversionError {
                from: "arguments",
                to: "Rect".to_owned(),
                message: Some("expected a Rect, a table, a Point and a Size, or 4 numbers".to_string()),
            }),
        })
    }
}

impl FromLua for LuaRect {
    fn from_lua(value: mlua::Value, _: &mlua::Lua) -> mlua::Result<Self> {
        if let mlua::Value::UserData(ud) = &value
            && let Ok(rect) = ud.borrow::<Self>()
        {
            return Ok(Self(rect.0));
        }
        let mlua::Value::Table(table) = value else {
            return Err(mlua::Error::FromLuaConversionError {
                from: value.type_name(),
                to: "Rect".to_owned(),
                message: Some("expected a table for Rect".to_string()),
            });
        };

        Self::from_table(&table)
    }
}

impl Display for LuaRect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Rect {{ x: {}, y: {}, width: {}, height: {} }}", self.0.loc.x, self.0.loc.y, self.0.size.w, self.0.size.h)
    }
}

impl UserData for LuaRect {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("x: number", |_, this| Ok(lua_number(this.0.loc.x)));
        fields.add_typed_field("y: number", |_, this| Ok(lua_number(this.0.loc.y)));
        fields.add_typed_field("width: number", |_, this| Ok(lua_number(this.0.size.w)));
        fields.add_typed_field("height: number", |_, this| Ok(lua_number(this.0.size.h)));
        fields.add_typed_field("position: Point", |_, this| Ok(LuaPoint(this.0.loc)));
        fields.add_field_method_set("position", |_, this, position: LuaPoint| {
            this.0.loc = position.0;
            Ok(())
        });
        fields.add_typed_field("size: Size", |_, this| Ok(LuaSize(this.0.size)));
        fields.add_field_method_set("size", |_, this, size: LuaSize| {
            this.0.size = size.0;
            Ok(())
        });
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Rect");
        add_display_as_text(methods);

        methods.add_typed_method("contains(point: Point): boolean", |_, this, point: LuaPoint| Ok(this.contains(point.0)));
        methods.add_typed_method("intersects(other: Rect): boolean", |_, this, other: Self| Ok(this.intersects(&other)));
        methods.add_typed_method("intersection(other: Rect): Rect?", |_, this, other: Self| Ok(this.intersection(&other)));
        methods.add_typed_method("merge(other: Rect): Rect", |_, this, other: Self| Ok(this.merge(&other)));
        methods.add_typed_method(
            [
                "inset(insets: Insets): Rect",
                "inset(all: number): Rect",
                "inset(vertical: number, horizontal: number): Rect",
                "inset(top: number, right: number, bottom: number, left: number): Rect",
            ],
            |_, this, args: mlua::MultiValue| {
                let insets = LuaInsets::from_args(&args.into_iter().collect::<Vec<_>>(), "rect:inset")?;
                this.inset(insets.top, insets.right, insets.bottom, insets.left)
            },
        );
        methods.add_typed_method("center(): Point", |_, this, ()| Ok(LuaPoint(this.center())));
        methods.add_typed_method(["constrain(point: Point): Point", "constrain(rect: Rect): Rect"], |lua, this, other: mlua::Value| {
            if is_rect(&other)? {
                this.constrain_rect(&Self::from_lua(other, lua)?).into_lua(lua)
            } else {
                LuaPoint(this.constrain_point(LuaPoint::from_lua(other, lua)?.0)).into_lua(lua)
            }
        });
        methods
            .add_typed_method("split(axis: SplitAxis, ratio: number, gap: number?): Rect, Rect", |_, this, (axis, ratio, gap): (String, f64, Option<f64>)| {
                this.split(SplitAxis::from_name(&axis)?, ratio, gap.unwrap_or_default())
            });

        methods.add_typed_operator(MetaMethod::Add, "add(offset: Point): Rect", |lua, (a, b): (mlua::Value, mlua::Value)| {
            let (rect, point) = if is_rect(&a)? { (a, b) } else { (b, a) };
            Self::from_lua(rect, lua)?.moved_by(LuaPoint::from_lua(point, lua)?.0)
        });
        methods.add_typed_operator(MetaMethod::Mul, "mul(factor: number): Rect", |lua, (a, b): (mlua::Value, mlua::Value)| {
            let (rect, factor) = scalar_operands(a, b).map_err(|_| mlua::Error::external("a rect is multiplied by a number"))?;
            Self::from_lua(rect, lua)?.scaled_by(factor)
        });
    }
}
