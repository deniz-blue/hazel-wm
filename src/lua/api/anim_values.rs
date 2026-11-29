use mlua::{IntoLua, Lua, Table, Value as LuaValue};
use smithay::utils::{Logical, Point, Rectangle, Size};

use crate::{
    core::{
        animation::{
            animated::Animated,
            value::{Value, ValueKind},
        },
        drawing::pixels::parse_hex_color,
    },
    lua::api::{
        anim::LuaAnimated,
        utils::{LuaPoint, LuaRect, LuaSize},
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
        LuaValue::String(text) => {
            let text = text.to_str()?;
            parse_hex_color(&text).map(Value::color_from_srgba).ok_or_else(|| {
                mlua::Error::external(format!("a colour must look like \"#rrggbb\" or \"#rrggbbaa\", got {text:?}"))
            })
        }
        LuaValue::Table(table) => {
            value_of_table(table, kind_of_table(table, expected)?)
        }
        LuaValue::UserData(data) => {
            if let Ok(point) = data.borrow::<LuaPoint<f64, Logical>>() {
                return Ok(Value::point(point.0));
            }
            if let Ok(point) = data.borrow::<LuaPoint<i32, Logical>>() {
                return Ok(Value::point(point.0.to_f64()));
            }
            if let Ok(size) = data.borrow::<LuaSize<f64, Logical>>() {
                return Ok(Value::size(size.0));
            }
            if let Ok(size) = data.borrow::<LuaSize<i32, Logical>>() {
                return Ok(Value::size(size.0.to_f64()));
            }
            if let Ok(rect) = data.borrow::<LuaRect>() {
                return Ok(Value::rect(rect.0.to_f64()));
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

fn hex_color(value: &Value) -> String {
    let channel = |part: f32| (part * 255.0).round() as u8;
    let [red, green, blue, alpha] = value.as_srgba();
    format!("#{:02x}{:02x}{:02x}{:02x}", channel(red), channel(green), channel(blue), channel(alpha))
}

pub fn value_into_lua(lua: &Lua, value: Value) -> mlua::Result<LuaValue> {
    match value.kind {
        ValueKind::Number => value.as_number().into_lua(lua),
        ValueKind::Point => LuaPoint(value.as_point()).into_lua(lua),
        ValueKind::Size => LuaSize(value.as_size()).into_lua(lua),
        ValueKind::Rect => LuaRect(value.as_rect().to_i32_round()).into_lua(lua),
        ValueKind::Color => hex_color(&value).into_lua(lua),
    }
}
