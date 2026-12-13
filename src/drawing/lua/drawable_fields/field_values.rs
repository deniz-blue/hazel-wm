use mlua::Value;
use smithay::utils::{Logical, Point};

use crate::{
    animation::{
        lua::{LuaAnimated, values::animated_from_lua},
        value::ValueKind,
    },
    drawing::{
        lua::color::LuaColor,
        pixels::Color,
        plain_or_animated::{Animatable, PlainOrAnimated},
    },
    geometry::{LuaPoint, insets::LuaInsets},
    lua::named_values::{quoted_name_list, value_named},
};

pub(super) fn is_animated(value: &Value) -> bool {
    matches!(value, Value::UserData(data) if data.is::<LuaAnimated>())
}

pub(super) fn plain_number(value: &Value, name: &str) -> mlua::Result<f64> {
    match value {
        Value::Integer(number) => Ok(*number as f64),
        Value::Number(number) if number.is_finite() => Ok(*number),
        Value::Number(number) => Err(mlua::Error::external(format!("{name} must be a finite number, got {number}"))),
        other => Err(mlua::Error::external(format!("{name} takes a number or an Animated number, got a {}", other.type_name()))),
    }
}

pub(super) fn number_within(value: &Value, name: &str, minimum: i32, maximum: i32) -> mlua::Result<f64> {
    let number = plain_number(value, name)?;
    if number < f64::from(minimum) || number > f64::from(maximum) {
        return Err(mlua::Error::external(format!("{name} must be between {minimum} and {maximum}, got {number}")));
    }
    Ok(number)
}

pub(super) fn integer_within(value: &Value, name: &str, minimum: i32, maximum: i32) -> mlua::Result<i32> {
    Ok(number_within(value, name, minimum, maximum)?.round() as i32)
}

pub(super) fn plain_colour(value: &Value, name: &str) -> mlua::Result<Color> {
    let color = LuaColor::of_value(value)
        .unwrap_or_else(|| Err(mlua::Error::external(format!("{name} takes a Color, a \"#rrggbb\" string or an Animated Color, got a {}", value.type_name()))));
    color.map(LuaColor::pixel).map_err(|error| mlua::Error::external(format!("{name}: {error}")))
}

pub(super) fn number_or_animated(
    previous: Option<&PlainOrAnimated<f64>>,
    value: &Value,
    name: &str,
    minimum: i32,
    maximum: i32,
    now_ms: f64,
) -> mlua::Result<PlainOrAnimated<f64>> {
    if is_animated(value) {
        let animation = animated_from_lua(value, Some(ValueKind::Number))?;
        let resting = previous.map_or_else(|| animation.target().as_number(), |previous| previous.value_at(now_ms));
        return Ok(PlainOrAnimated::animated_from(previous, animation, resting, now_ms));
    }
    Ok(PlainOrAnimated::Plain(number_within(value, name, minimum, maximum)?))
}

pub(crate) fn colour_or_animated(previous: Option<&PlainOrAnimated<Color>>, value: &Value, name: &str, now_ms: f64) -> mlua::Result<PlainOrAnimated<Color>> {
    if is_animated(value) {
        let animation = animated_from_lua(value, Some(ValueKind::Color))?;
        let resting = previous.map_or_else(|| Color::from_value(animation.target()), |previous| previous.value_at(now_ms));
        return Ok(PlainOrAnimated::animated_from(previous, animation, resting, now_ms));
    }
    Ok(PlainOrAnimated::Plain(plain_colour(value, name)?))
}

fn value_or_animated<T: Animatable>(
    previous: Option<&PlainOrAnimated<T>>,
    value: &Value,
    kind: ValueKind,
    plain: impl FnOnce(&Value) -> mlua::Result<T>,
    now_ms: f64,
) -> mlua::Result<PlainOrAnimated<T>> {
    if is_animated(value) {
        let animation = animated_from_lua(value, Some(kind))?;
        let resting = previous.map_or_else(|| T::from_value(animation.target()), |previous| previous.value_at(now_ms));
        return Ok(PlainOrAnimated::animated_from(previous, animation, resting, now_ms));
    }
    Ok(PlainOrAnimated::Plain(plain(value)?))
}

pub(super) fn point_or_animated(
    previous: Option<&PlainOrAnimated<Point<f64, Logical>>>,
    value: &Value,
    name: &str,
    now_ms: f64,
) -> mlua::Result<PlainOrAnimated<Point<f64, Logical>>> {
    let plain = |value: &Value| match value {
        Value::UserData(_) | Value::Table(_) => LuaPoint::from_value(value.clone()).map(|point| point.0),
        other => Err(mlua::Error::external(format!("{name} takes a Point or an Animated Point, got a {}", other.type_name()))),
    };
    value_or_animated(previous, value, ValueKind::Point, plain, now_ms)
}

pub(super) fn insets_or_animated(
    previous: Option<&PlainOrAnimated<LuaInsets>>,
    value: &Value,
    name: &str,
    now_ms: f64,
) -> mlua::Result<PlainOrAnimated<LuaInsets>> {
    let plain = |value: &Value| match value {
        Value::Integer(_) | Value::Number(_) | Value::UserData(_) | Value::Table(_) => LuaInsets::from_args(std::slice::from_ref(value), name),
        other => Err(mlua::Error::external(format!("{name} takes Insets or an Animated Insets, got a {}", other.type_name()))),
    };
    value_or_animated(previous, value, ValueKind::Insets, plain, now_ms)
}

pub(super) const fn absent(value: &Value) -> bool {
    matches!(value, Value::Nil | Value::Boolean(false))
}

pub(super) fn boolean(value: &Value, name: &str) -> mlua::Result<bool> {
    match value {
        Value::Boolean(boolean) => Ok(*boolean),
        other => Err(mlua::Error::external(format!("{name} takes a boolean, got a {}", other.type_name()))),
    }
}

pub(super) fn named_field_value<T: Copy>(table: &[(&'static str, T)], field: &str, value: &Value) -> mlua::Result<T> {
    let Value::String(name) = value else {
        return Err(mlua::Error::external(format!("{field} takes {}, got a {}", quoted_name_list(table), value.type_name())));
    };
    let name = name.to_str()?;
    value_named(table, &name).ok_or_else(|| mlua::Error::external(format!("{field} must be {}, got {:?}", quoted_name_list(table), &*name)))
}
