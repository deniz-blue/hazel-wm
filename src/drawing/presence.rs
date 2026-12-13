use crate::animation::{
    animated::{Animated, Motion},
    spring::Spring,
    value::{Value, ValueKind},
};

#[derive(Debug)]
pub struct Presence {
    shown: bool,
    animation: Option<Animated>,
    pub leaving: bool,
}

impl Presence {
    pub const fn complete() -> Self {
        Self { shown: true, animation: None, leaving: false }
    }

    pub const fn arriving() -> Self {
        Self { shown: false, animation: None, leaving: false }
    }

    fn current(&self, now_ms: f64) -> f64 {
        self.animation.as_ref().map_or(if self.shown { 1.0 } else { 0.0 }, |animation| animation.value_at(now_ms).as_number())
    }

    pub fn amount_at(&mut self, shown: bool, spring: Option<Spring>, now_ms: f64) -> f64 {
        let wanted = shown && !self.leaving;
        let Some(spring) = spring else {
            self.animation = None;
            self.shown = wanted;
            return if wanted { 1.0 } else { 0.0 };
        };
        if self.shown != wanted {
            let velocity = self.animation.as_ref().map_or(Value::zero(ValueKind::Number), |animation| animation.velocity_at(now_ms));
            let animation = Animated::new(Motion::Spring { target: Value::number(if wanted { 1.0 } else { 0.0 }), spring, released: None });
            animation.start_once(Value::number(self.current(now_ms)), velocity, now_ms);
            self.animation = Some(animation);
            self.shown = wanted;
        }
        self.current(now_ms)
    }

    pub fn settled(&self, now_ms: f64) -> bool {
        self.animation.as_ref().is_none_or(|animation| animation.settled(now_ms))
    }

    pub fn is_gone(&self, now_ms: f64) -> bool {
        self.leaving && !self.shown && self.settled(now_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_spring_presence_follows_visibility_at_once() {
        let mut presence = Presence::arriving();
        assert_eq!(presence.amount_at(true, None, 0.0), 1.0);
        assert_eq!(presence.amount_at(false, None, 1.0), 0.0);
    }

    #[test]
    fn an_arriving_child_grows_from_nothing_and_settles_whole() {
        let mut presence = Presence::arriving();
        let spring = Some(Spring::default());
        assert_eq!(presence.amount_at(true, spring, 0.0), 0.0);
        let early = presence.amount_at(true, spring, 40.0);
        assert!(early > 0.0 && early < 1.0, "{early}");
        assert!(!presence.settled(40.0));
        assert_eq!(presence.amount_at(true, spring, 5000.0), 1.0);
        assert!(presence.settled(5000.0));
    }

    #[test]
    fn a_leaving_child_shrinks_and_then_is_gone() {
        let mut presence = Presence::complete();
        let spring = Some(Spring::default());
        presence.leaving = true;
        let early = presence.amount_at(true, spring, 0.0);
        assert_eq!(early, 1.0);
        assert!(!presence.is_gone(10.0));
        assert!(presence.amount_at(true, spring, 40.0) < 1.0);
        assert_eq!(presence.amount_at(true, spring, 5000.0), 0.0);
        assert!(presence.is_gone(5000.0));
    }

    #[test]
    fn turning_back_mid_shrink_continues_from_the_size_it_had() {
        let mut presence = Presence::complete();
        let spring = Some(Spring::default());
        presence.amount_at(false, spring, 0.0);
        let shrunk = presence.amount_at(false, spring, 60.0);
        presence.amount_at(true, spring, 60.0);
        let at_turn = presence.amount_at(true, spring, 60.0);
        assert!((at_turn - shrunk).abs() < 1e-9 && shrunk < 1.0);
    }
}
