use crate::lua::api::unknown_fields::add_unknown_field_errors;
use mlua::{Lua, Table, UserData, Value as LuaValue};

use crate::{
    core::{
        GlobalHazel,
        animation::{
            animated::{Animated, Motion},
            easing::Easing,
            spring::Spring,
            value::ValueKind,
        },
    },
    lua::api::anim_values::{animated_from_lua, plain_value_from_lua, value_into_lua},
    lua_typedef,
};

#[derive(Clone, Debug)]
pub struct LuaAnimated(pub Animated);

fn frame_time_ms() -> mlua::Result<f64> {
    GlobalHazel::with(|hazel| hazel.compositor.frame_clock.now_ms())
}

impl UserData for LuaAnimated {
    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Animated");
        methods.add_method("now", |lua, this, _: ()| value_into_lua(lua, this.0.value_at(frame_time_ms()?)));
        methods.add_method("target", |lua, this, _: ()| value_into_lua(lua, this.0.target()));
        methods.add_method("settled", |_, this, _: ()| Ok(this.0.settled(frame_time_ms()?)));
        methods.add_meta_method(mlua::MetaMethod::ToString, |_, this, _: ()| {
            Ok(format!("Animated {}", this.0.kind().name()))
        });
    }
}

fn positive_milliseconds(ms: f64, what: &str) -> mlua::Result<f64> {
    if ms.is_finite() && ms >= 0.0 {
        Ok(ms)
    } else {
        Err(mlua::Error::external(format!("{what} must be a finite number of milliseconds, 0 or more, got {ms}")))
    }
}

fn spring_from_options(options: Option<Table>) -> mlua::Result<Spring> {
    let mut spring = Spring::default();
    let Some(options) = options else {
        return Ok(spring);
    };
    for pair in options.pairs::<String, f64>() {
        let (name, number) = pair?;
        if !(number.is_finite() && number > 0.0) {
            return Err(mlua::Error::external(format!("spring {name} must be above 0, got {number}")));
        }
        match name.as_str() {
            "stiffness" => spring.stiffness = number,
            "damping_ratio" => spring.damping_ratio = number,
            other => {
                return Err(mlua::Error::external(format!(
                    "a spring has stiffness and damping_ratio, not {other:?}"
                )));
            }
        }
    }
    Ok(spring)
}

fn spring(_: &Lua, (target, options): (LuaValue, Option<Table>)) -> mlua::Result<LuaAnimated> {
    let target = plain_value_from_lua(&target, None)?;
    let spring = spring_from_options(options)?;
    Ok(LuaAnimated(Animated::new(Motion::Spring { target, spring, released: None })))
}

fn tween(_: &Lua, (target, duration_ms, easing): (LuaValue, f64, Option<String>)) -> mlua::Result<LuaAnimated> {
    let target = plain_value_from_lua(&target, None)?;
    let duration_ms = positive_milliseconds(duration_ms, "a tween's duration")?;
    let easing = match easing {
        None => Easing::EaseOut,
        Some(name) => Easing::from_name(&name).ok_or_else(|| {
            mlua::Error::external(format!("easing must be {}, got {name:?}", Easing::NAMES))
        })?,
    };
    Ok(LuaAnimated(Animated::new(Motion::Tween { target, duration_ms, easing, start: None })))
}

fn throttle(_: &Lua, (inner, interval_ms): (LuaValue, f64)) -> mlua::Result<LuaAnimated> {
    let inner = animated_from_lua(&inner, None)?;
    let interval_ms = positive_milliseconds(interval_ms, "a throttle's interval")?;
    Ok(LuaAnimated(Animated::new(Motion::Throttle { inner, interval_ms, start_ms: None })))
}

fn delay(_: &Lua, (inner, delay_ms): (LuaValue, f64)) -> mlua::Result<LuaAnimated> {
    let inner = animated_from_lua(&inner, None)?;
    let delay_ms = positive_milliseconds(delay_ms, "a delay")?;
    Ok(LuaAnimated(Animated::new(Motion::Delay { inner, delay_ms })))
}

fn mix(_: &Lua, (from, to, amount): (LuaValue, LuaValue, LuaValue)) -> mlua::Result<LuaAnimated> {
    let from = animated_from_lua(&from, None)?;
    let to = animated_from_lua(&to, Some(from.kind()))?;
    let amount = animated_from_lua(&amount, Some(ValueKind::Number))?;
    Ok(LuaAnimated(Animated::new(Motion::Mix { from, to, amount })))
}

pub fn register(lua: &Lua) -> mlua::Result<()> {
    let anim = lua.create_table()?;
    anim.set("spring", lua.create_function(spring)?)?;
    anim.set("tween", lua.create_function(tween)?)?;
    anim.set("throttle", lua.create_function(throttle)?)?;
    anim.set("delay", lua.create_function(delay)?)?;
    anim.set("mix", lua.create_function(mix)?)?;
    lua.globals().set("Anim", anim)
}

lua_typedef!(Animated => LuaAnimated {
    fn now() -> AnimatableValue;
    fn target() -> AnimatableValue;
    fn settled() -> boolean;
});

pub const ANIM_TYPEDEFS: &[&str] = &[
    "---@alias AnimatableValue number|Point|Size|Rect|string",
    "---@alias AnimatedOr<T> T|Animated",
    "",
    "---@class SpringOptions",
    "---@field stiffness number? above 0; the default is 400",
    "---@field damping_ratio number? above 0; 1 does not overshoot, below 1 bounces; the default is 1",
    "",
    "Anim = {}",
    "",
    "---@param to AnimatableValue",
    "---@param options SpringOptions?",
    "---@return Animated",
    "function Anim.spring(to, options) end",
    "",
    "---@param to AnimatableValue",
    "---@param ms number",
    "---@param easing \"linear\"|\"ease_in\"|\"ease_out\"|\"ease_in_out\"? the default is \"ease_out\"",
    "---@return Animated",
    "function Anim.tween(to, ms, easing) end",
    "",
    "---@param value AnimatedOr<AnimatableValue>",
    "---@param ms number",
    "---@return Animated",
    "function Anim.throttle(value, ms) end",
    "",
    "---@param value AnimatedOr<AnimatableValue>",
    "---@param ms number",
    "---@return Animated",
    "function Anim.delay(value, ms) end",
    "",
    "---@param a AnimatedOr<AnimatableValue>",
    "---@param b AnimatedOr<AnimatableValue>",
    "---@param t AnimatedOr<number>",
    "---@return Animated",
    "function Anim.mix(a, b, t) end",
    "",
];
