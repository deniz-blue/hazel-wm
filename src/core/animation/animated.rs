use std::{cell::RefCell, rc::Rc};

use crate::core::animation::{
    easing::Easing,
    spring::{Spring, SpringMotion},
    value::{Value, ValueKind},
};

#[derive(Clone, Copy, Debug)]
pub struct TweenStart {
    pub value: Value,
    pub time_ms: f64,
}

#[derive(Debug)]
pub enum Motion {
    Fixed(Value),
    Spring { target: Value, spring: Spring, released: Option<SpringMotion> },
    Tween { target: Value, duration_ms: f64, easing: Easing, start: Option<TweenStart> },
    Throttle { inner: Animated, interval_ms: f64, start_ms: Option<f64> },
    Delay { inner: Animated, delay_ms: f64 },
    Mix { from: Animated, to: Animated, amount: Animated },
}

#[derive(Clone, Debug)]
pub struct Animated(Rc<RefCell<Motion>>);

const VELOCITY_STEP_MS: f64 = 1.0;

impl Animated {
    pub fn new(motion: Motion) -> Self {
        Self(Rc::new(RefCell::new(motion)))
    }

    pub fn fixed(value: Value) -> Self {
        Self::new(Motion::Fixed(value))
    }

    pub fn is_same(&self, other: &Animated) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    pub fn is_fixed(&self) -> bool {
        matches!(*self.0.borrow(), Motion::Fixed(_))
    }

    pub fn kind(&self) -> ValueKind {
        match &*self.0.borrow() {
            Motion::Fixed(value) => value.kind,
            Motion::Spring { target, .. } | Motion::Tween { target, .. } => target.kind,
            Motion::Throttle { inner, .. } | Motion::Delay { inner, .. } => inner.kind(),
            Motion::Mix { from, .. } => from.kind(),
        }
    }

    pub fn target(&self) -> Value {
        match &*self.0.borrow() {
            Motion::Fixed(value) => *value,
            Motion::Spring { target, .. } | Motion::Tween { target, .. } => *target,
            Motion::Throttle { inner, .. } | Motion::Delay { inner, .. } => inner.target(),
            Motion::Mix { from, to, amount } => from.target().lerp(&to.target(), amount.target().as_number()),
        }
    }

    pub fn start_once(&self, from: Value, velocity: Value, now_ms: f64) {
        let mut motion = self.0.borrow_mut();
        match &mut *motion {
            Motion::Fixed(_) => {}
            Motion::Spring { target, spring, released } => {
                released.get_or_insert(SpringMotion {
                    spring: *spring,
                    target: *target,
                    start: from,
                    start_velocity_per_ms: velocity,
                    start_ms: now_ms,
                });
            }
            Motion::Tween { start, .. } => {
                start.get_or_insert(TweenStart { value: from, time_ms: now_ms });
            }
            Motion::Throttle { inner, start_ms, .. } => {
                start_ms.get_or_insert(now_ms);
                inner.start_once(from, velocity, now_ms);
            }
            Motion::Delay { inner, delay_ms } => {
                inner.start_once(from, Value::zero(from.kind), now_ms + *delay_ms);
            }
            Motion::Mix { from: mix_from, to, amount } => {
                mix_from.start_once(from, velocity, now_ms);
                to.start_once(from, velocity, now_ms);
                amount.start_once(Value::number(0.0), Value::number(0.0), now_ms);
            }
        }
    }

    pub fn value_at(&self, time_ms: f64) -> Value {
        match &*self.0.borrow() {
            Motion::Fixed(value) => *value,
            Motion::Spring { target, released, .. } => {
                released.as_ref().map_or(*target, |motion| motion.value_at(time_ms))
            }
            Motion::Tween { target, duration_ms, easing, start } => match start {
                None => *target,
                Some(start) => {
                    let linear = if *duration_ms <= 0.0 { 1.0 } else { (time_ms - start.time_ms) / duration_ms };
                    start.value.lerp(target, easing.progress(linear))
                }
            },
            Motion::Throttle { inner, interval_ms, start_ms } => match start_ms {
                Some(start) if !inner.settled(time_ms) && *interval_ms > 0.0 => {
                    let steps = ((time_ms - start) / interval_ms).floor().max(0.0);
                    inner.value_at(start + steps * interval_ms)
                }
                _ => inner.value_at(time_ms),
            },
            Motion::Delay { inner, .. } => inner.value_at(time_ms),
            Motion::Mix { from, to, amount } => {
                from.value_at(time_ms).lerp(&to.value_at(time_ms), amount.value_at(time_ms).as_number())
            }
        }
    }

    pub fn velocity_at(&self, time_ms: f64) -> Value {
        match &*self.0.borrow() {
            Motion::Fixed(value) => Value::zero(value.kind),
            Motion::Throttle { inner, .. } | Motion::Delay { inner, .. } => inner.velocity_at(time_ms),
            _ => {
                let here = self.value_at(time_ms);
                let next = self.value_at(time_ms + VELOCITY_STEP_MS);
                next.map(&here, |later, now| (later - now) / VELOCITY_STEP_MS)
            }
        }
    }

    pub fn settled(&self, time_ms: f64) -> bool {
        match &*self.0.borrow() {
            Motion::Fixed(_) => true,
            Motion::Spring { released, .. } => released.as_ref().is_none_or(|motion| motion.settled(time_ms)),
            Motion::Tween { duration_ms, start, .. } => {
                start.as_ref().is_none_or(|start| time_ms >= start.time_ms + duration_ms)
            }
            Motion::Throttle { inner, .. } | Motion::Delay { inner, .. } => inner.settled(time_ms),
            Motion::Mix { from, to, amount } => {
                from.settled(time_ms) && to.settled(time_ms) && amount.settled(time_ms)
            }
        }
    }
}
