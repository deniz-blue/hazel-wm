use crate::animation::{
    animated::Animated,
    value::{Value, ValueKind},
};

#[derive(Clone, Debug, Default)]
pub struct AnimatedProperty {
    animation: Option<Animated>,
    assignments: u64,
}

impl AnimatedProperty {
    pub fn animation(&self) -> Option<Animated> {
        self.animation.clone()
    }

    pub const fn is_set(&self) -> bool {
        self.animation.is_some()
    }

    pub fn drawn(&self, now_ms: f64, resting: Value) -> Value {
        self.animation.as_ref().map_or(resting, |animation| animation.value_at(now_ms))
    }

    pub fn velocity_at(&self, now_ms: f64, kind: ValueKind) -> Value {
        self.animation.as_ref().map_or_else(|| Value::zero(kind), |animation| animation.velocity_at(now_ms))
    }

    pub fn assign(&mut self, animation: Animated, resting: Value, now_ms: f64) {
        let from = self.drawn(now_ms, resting);
        self.assign_from(animation, from, now_ms);
    }

    pub fn assign_from(&mut self, animation: Animated, from: Value, now_ms: f64) {
        let velocity = self.velocity_at(now_ms, from.kind);
        animation.start_once(from, velocity, now_ms);
        self.animation = Some(animation);
        self.assignments += 1;
    }

    pub fn clear(&mut self) {
        self.animation = None;
        self.assignments += 1;
    }

    pub fn settled(&self, now_ms: f64) -> bool {
        self.animation.as_ref().is_none_or(|animation| animation.settled(now_ms))
    }

    pub const fn assignments(&self) -> u64 {
        self.assignments
    }
}
