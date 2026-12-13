use smithay::utils::{Logical, Point};

use crate::{
    animation::{animated::Animated, value::Value},
    drawing::pixels::Color,
    geometry::insets::LuaInsets,
};

pub trait Animatable: Copy {
    fn into_value(self) -> Value;
    fn from_value(value: Value) -> Self;
}

impl Animatable for f64 {
    fn into_value(self) -> Value {
        Value::number(self)
    }

    fn from_value(value: Value) -> Self {
        value.as_number()
    }
}

impl Animatable for Color {
    fn into_value(self) -> Value {
        Value::color_from_srgba(self)
    }

    fn from_value(value: Value) -> Self {
        value.as_srgba()
    }
}

impl Animatable for Point<f64, Logical> {
    fn into_value(self) -> Value {
        Value::point(self)
    }

    fn from_value(value: Value) -> Self {
        value.as_point()
    }
}

impl Animatable for LuaInsets {
    fn into_value(self) -> Value {
        Value::insets(self.sides())
    }

    fn from_value(value: Value) -> Self {
        Self::from_sides(value.components)
    }
}

#[derive(Clone, Debug)]
pub enum PlainOrAnimated<T> {
    Plain(T),
    Animated(Animated),
}

impl<T: Animatable> PlainOrAnimated<T> {
    pub fn value_at(&self, now_ms: f64) -> T {
        match self {
            Self::Plain(value) => *value,
            Self::Animated(animation) => T::from_value(animation.value_at(now_ms)),
        }
    }

    pub fn animation(&self) -> Animated {
        match self {
            Self::Plain(value) => Animated::fixed(value.into_value()),
            Self::Animated(animation) => animation.clone(),
        }
    }

    pub fn animated_from(previous: Option<&Self>, animation: Animated, resting: T, now_ms: f64) -> Self {
        let (from, velocity) = match previous {
            Some(Self::Animated(previous)) => (previous.value_at(now_ms), previous.velocity_at(now_ms)),
            Some(Self::Plain(value)) => (value.into_value(), Value::zero(animation.kind())),
            None => (resting.into_value(), Value::zero(animation.kind())),
        };
        animation.start_once(from, velocity, now_ms);
        Self::Animated(animation)
    }

    pub fn settled(&self, now_ms: f64) -> bool {
        match self {
            Self::Plain(_) => true,
            Self::Animated(animation) => animation.settled(now_ms),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animation::animated::Motion;

    #[test]
    fn an_animated_colour_rests_on_its_target() {
        let red = [1.0, 0.0, 0.0, 1.0];
        let tween = Animated::new(Motion::Tween {
            target: Value::color_from_srgba(red),
            duration_ms: 50.0,
            easing: crate::animation::easing::Easing::Linear,
            start: None,
        });
        let colour = PlainOrAnimated::animated_from(None, tween, [0.0, 0.0, 1.0, 1.0], 0.0);
        let [r, g, b, a] = colour.value_at(50.0);
        assert!((r - 1.0).abs() < 1e-4 && g.abs() < 1e-4 && b.abs() < 1e-4 && (a - 1.0).abs() < 1e-4);
    }
}
