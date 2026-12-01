use mlua::{IntoLua, Lua, Table, Value as LuaValue};
use smithay::utils::{Point, Rectangle, Size};

use crate::{
    core::{
        animation::{
            animated::Animated,
            value::{Value, ValueKind},
        },
    },
    lua::api::{
        anim::LuaAnimated,
        color::LuaColor,
        insets::{LuaInsets, SIDE_NAMES},
        geometry::{LuaPoint, LuaRect, LuaSize},
    },
};

fn kind_mismatch(expected: ValueKind, got: ValueKind) -> mlua::Error {
    mlua::Error::external(format!("expected a {} here, got a {}", expected.name(), got.name()))
}

fn number_field(table: &Table, name: &str, index: i64) -> mlua::Result<f64> {
    match table.get::<Option<f64>>(name)? {
        Some(number) => Ok(number),
        None => table
            .get::<Option<f64>>(index)?
            .ok_or_else(|| mlua::Error::external(format!("the table has no `{name}`"))),
    }
}

fn names_a_side(table: &Table) -> bool {
    SIDE_NAMES.iter().any(|side| table.contains_key(*side).unwrap_or(false))
}

fn kind_of_table(table: &Table, expected: Option<ValueKind>) -> mlua::Result<ValueKind> {
    let has = |name: &str| table.contains_key(name).unwrap_or(false);
    let (has_point, has_size) = (has("x") && has("y"), has("width") && has("height"));
    match expected {
        Some(ValueKind::Point) if has_point => return Ok(ValueKind::Point),
        Some(ValueKind::Size) if has_size => return Ok(ValueKind::Size),
        Some(kind) if !has_point && !has_size => return Ok(kind),
        _ => {}
    }
    match (has_point, has_size) {
        (true, true) => Ok(ValueKind::Rect),
        (true, false) => Ok(ValueKind::Point),
        (false, true) => Ok(ValueKind::Size),
        (false, false) => Err(mlua::Error::external(
            "a table to animate needs x and y, width and height, or all four",
        )),
    }
}

fn value_of_table(table: &Table, kind: ValueKind) -> mlua::Result<Value> {
    let field = |name: &str, index: i64| number_field(table, name, index);
    match kind {
        ValueKind::Point => Ok(Value::point(Point::new(field("x", 1)?, field("y", 2)?))),
        ValueKind::Size => {
            let size = Size::new(field("width", 1)?, field("height", 2)?);
            if !(size.w >= 0.0 && size.h >= 0.0) {
                return Err(mlua::Error::external("a size cannot be negative or NaN"));
            }
            Ok(Value::size(size))
        }
        ValueKind::Rect => Ok(Value::rect(Rectangle::new(
            Point::new(field("x", 1)?, field("y", 2)?),
            Size::new(field("width", 3)?, field("height", 4)?),
        ))),
        other => Err(mlua::Error::external(format!("a table cannot be a {}", other.name()))),
    }
}

fn plain_value(value: &LuaValue, expected: Option<ValueKind>) -> mlua::Result<Value> {
    match value {
        LuaValue::Integer(number) => Ok(Value::number(*number as f64)),
        LuaValue::Number(number) => Ok(Value::number(*number)),
        LuaValue::String(text) => Ok(Value::color(LuaColor::from_hex(&text.to_str()?)?.0)),
        LuaValue::Table(table) if expected == Some(ValueKind::Insets) || names_a_side(table) => Ok(Value::insets(LuaInsets::from_args(std::slice::from_ref(value), "an Insets table")?.sides())),
        LuaValue::Table(table) => {
            value_of_table(table, kind_of_table(table, expected)?)
        }
        LuaValue::UserData(data) => {
            if let Ok(point) = data.borrow::<LuaPoint>() {
                return Ok(Value::point(point.0));
            }
            if let Ok(size) = data.borrow::<LuaSize>() {
                return Ok(Value::size(size.0));
            }
            if let Ok(insets) = data.borrow::<LuaInsets>() {
                return Ok(Value::insets(insets.sides()));
            }
            if let Ok(color) = data.borrow::<LuaColor>() {
                return Ok(Value::color(color.0));
            }
            if let Ok(rect) = data.borrow::<LuaRect>() {
                return Ok(Value::rect(rect.0));
            }
            Err(mlua::Error::external("this userdata cannot be animated"))
        }
        other => Err(mlua::Error::external(format!("a {} cannot be animated", other.type_name()))),
    }
}

pub fn animated_from_lua(value: &LuaValue, expected: Option<ValueKind>) -> mlua::Result<Animated> {
    let animated = match value {
        LuaValue::UserData(data) if data.is::<LuaAnimated>() => data.borrow::<LuaAnimated>()?.0.clone(),
        other => Animated::fixed(plain_value(other, expected)?),
    };
    match expected {
        Some(kind) if animated.kind() != kind => Err(kind_mismatch(kind, animated.kind())),
        _ => Ok(animated),
    }
}

pub fn plain_value_from_lua(value: &LuaValue, expected: Option<ValueKind>) -> mlua::Result<Value> {
    if matches!(value, LuaValue::UserData(data) if data.is::<LuaAnimated>()) {
        return Err(mlua::Error::external("expected a plain value here, not an animated one"));
    }
    let plain = plain_value(value, expected)?;
    match expected {
        Some(kind) if plain.kind != kind => Err(kind_mismatch(kind, plain.kind)),
        _ => Ok(plain),
    }
}

pub fn value_into_lua(lua: &Lua, value: Value) -> mlua::Result<LuaValue> {
    match value.kind {
        ValueKind::Number => value.as_number().into_lua(lua),
        ValueKind::Point => LuaPoint(value.as_point()).into_lua(lua),
        ValueKind::Size => LuaSize(value.as_size()).into_lua(lua),
        ValueKind::Rect => LuaRect(value.as_rect()).into_lua(lua),
        ValueKind::Color => LuaColor(value.as_color()).into_lua(lua),
        ValueKind::Insets => LuaInsets::from_sides(value.components).into_lua(lua),
    }
}
