use crate::core::animation::{animated::Animated, value::Value};

#[derive(Clone, Debug, Default)]
pub struct AnimatedProperty {
    animation: Option<Animated>,
    assignments: u64,
}

impl AnimatedProperty {
    pub fn animation(&self) -> Option<Animated> {
        self.animation.clone()
    }

    pub fn is_set(&self) -> bool {
        self.animation.is_some()
    }

    pub fn drawn(&self, now_ms: f64, resting: Value) -> Value {
        self.animation.as_ref().map_or(resting, |animation| animation.value_at(now_ms))
    }

    pub fn assign(&mut self, animation: Animated, resting: Value, now_ms: f64) {
        let from = self.drawn(now_ms, resting);
        let velocity = self
            .animation
            .as_ref()
            .map_or(Value::zero(from.kind), |previous| previous.velocity_at(now_ms));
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

    pub fn assignments(&self) -> u64 {
        self.assignments
    }
}
