use crate::lua::api::metamethods::add_text_metamethods;
use crate::lua::api::unknown_fields::add_unknown_field_errors;
use mlua::{Lua, Table, UserData, Value as LuaValue};

use crate::{
    core::{
        GlobalHazel,
        animation::{
            animated::{Animated, Motion},
            easing::Easing,
            spring::Spring,
            value::{Value, ValueKind},
        },
    },
    lua::{
        api::anim_values::{animated_from_lua, plain_value_from_lua, value_into_lua},
        typedefs::{
            TableShape,
            typed_registration::{GlobalClass, TypedFields, TypedMethods},
        },
    },
};

pub const SPRING_OPTIONS: TableShape = TableShape {
    name: "SpringOptions",
    description: None,
    fields: &[
        "stiffness: number? # above 0; the default is 400",
        "damping_ratio: number? # above 0; 1 does not overshoot, below 1 bounces; the default is 1",
    ],
};

#[derive(Clone, Debug)]
pub struct LuaAnimated(pub Animated);

impl LuaAnimated {
    pub fn settled_or(animation: Option<Animated>, resting: Value) -> Self {
        Self(animation.unwrap_or_else(|| Animated::fixed(resting)))
    }
}

fn frame_time_ms() -> mlua::Result<f64> {
    GlobalHazel::with(|hazel| hazel.compositor.frame_clock.now_ms())
}

impl UserData for LuaAnimated {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("target: AnimatableValue", |lua, this| value_into_lua(lua, this.0.target()));
    }

    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Animated");
        methods.add_typed_method("now(): AnimatableValue", |lua, this, (): ()| value_into_lua(lua, this.0.value_at(frame_time_ms()?)));
        methods.add_typed_method("settled(): boolean", |_, this, (): ()| Ok(this.0.settled(frame_time_ms()?)));
        add_text_metamethods(methods, |_, this| Ok(format!("Animated {}", this.0.kind().name())));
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
    let animated = GlobalClass::new(lua, "Animated")?;
    animated.add_function("spring(to: AnimatableValue, options: SpringOptions?): Animated", spring)?;
    animated.add_function(
        "tween(to: AnimatableValue, ms: number, easing: (\"linear\"|\"ease_in\"|\"ease_out\"|\"ease_in_out\")?): Animated # easing defaults to \"ease_out\"",
        tween,
    )?;
    animated.add_function("throttle(value: AnimatedOr<AnimatableValue>, ms: number): Animated", throttle)?;
    animated.add_function("delay(value: AnimatedOr<AnimatableValue>, ms: number): Animated", delay)?;
    animated.add_function("mix(a: AnimatedOr<AnimatableValue>, b: AnimatedOr<AnimatableValue>, t: AnimatedOr<number>): Animated", mix)?;
    animated.install()
}

