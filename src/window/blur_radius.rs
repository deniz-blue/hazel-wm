use crate::{
    animation::{
        animated::{Animated, Motion},
        property::AnimatedProperty,
        spring::Spring,
        value::Value,
    },
    render::blur::LARGEST_BLUR_RADIUS,
};

#[derive(Debug)]
pub struct WindowBlurRadius {
    property: AnimatedProperty,
    follows_wm: bool,
}

impl Default for WindowBlurRadius {
    fn default() -> Self {
        Self { property: AnimatedProperty::default(), follows_wm: true }
    }
}

impl WindowBlurRadius {
    pub fn animation(&self) -> Option<Animated> {
        if self.follows_wm { None } else { self.property.animation() }
    }

    pub fn at(&self, now_ms: f64, wm_radius: f64) -> f64 {
        if self.follows_wm && self.property.settled(now_ms) {
            return wm_radius;
        }
        self.property.drawn(now_ms, Value::number(wm_radius)).as_number().clamp(0.0, LARGEST_BLUR_RADIUS)
    }

    pub fn override_with(&mut self, animation: Animated, wm_radius: f64, now_ms: f64) {
        if self.follows_wm && self.property.is_set() && self.property.settled(now_ms) {
            self.property.clear();
        }
        self.follows_wm = false;
        self.property.assign(animation, Value::number(wm_radius), now_ms);
    }

    pub fn follow_wm(&mut self, wm_radius: f64, now_ms: f64) {
        if self.follows_wm {
            return;
        }
        self.follows_wm = true;
        let back = Animated::new(Motion::Spring { target: Value::number(wm_radius), spring: Spring::default(), released: None });
        self.property.assign(back, Value::number(wm_radius), now_ms);
    }

    pub const fn assignments(&self) -> u64 {
        self.property.assignments()
    }

    pub fn settled(&self, now_ms: f64) -> bool {
        self.property.settled(now_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animation::easing::Easing;

    const WM: f64 = 24.0;

    fn tween_to(radius: f64) -> Animated {
        Animated::new(Motion::Tween { target: Value::number(radius), duration_ms: 100.0, easing: Easing::Linear, start: None })
    }

    #[test]
    fn a_window_that_was_never_set_draws_the_wm_radius_and_has_no_animation() {
        let blur = WindowBlurRadius::default();
        assert_eq!(blur.at(0.0, WM), WM);
        assert!(blur.animation().is_none());
        assert!(blur.settled(0.0));
    }

    #[test]
    fn setting_from_following_starts_at_the_wm_radius_and_ends_at_the_target() {
        let mut blur = WindowBlurRadius::default();
        blur.override_with(tween_to(48.0), WM, 1000.0);
        assert_eq!(blur.at(1000.0, WM), WM);
        assert_eq!(blur.at(1050.0, WM), 36.0);
        assert!(!blur.settled(1050.0));
        assert_eq!(blur.at(1100.0, WM), 48.0);
        assert!(blur.settled(1100.0));
    }

    #[test]
    fn going_back_to_following_settles_on_the_wm_radius_and_then_tracks_it() {
        let mut blur = WindowBlurRadius::default();
        blur.override_with(Animated::fixed(Value::number(96.0)), WM, 0.0);
        blur.follow_wm(WM, 1000.0);
        assert!(blur.animation().is_none());
        assert_eq!(blur.at(1000.0, WM), 96.0);
        assert!(!blur.settled(1000.0));
        let end = (1000..20000).map(f64::from).find(|&t| blur.settled(t)).unwrap();
        assert_eq!(blur.at(end, WM), WM);
        assert_eq!(blur.at(end, 60.0), 60.0);
    }

    #[test]
    fn setting_after_following_again_starts_from_the_wm_radius_not_the_old_override() {
        let mut blur = WindowBlurRadius::default();
        blur.override_with(Animated::fixed(Value::number(96.0)), WM, 0.0);
        blur.follow_wm(WM, 0.0);
        blur.override_with(tween_to(0.0), 60.0, 100_000.0);
        assert_eq!(blur.at(100_000.0, 60.0), 60.0);
    }

    #[test]
    fn following_while_already_following_changes_nothing() {
        let mut blur = WindowBlurRadius::default();
        blur.follow_wm(WM, 0.0);
        assert_eq!(blur.assignments(), 0);
    }

    #[test]
    fn an_overshooting_animation_is_drawn_within_the_largest_radius() {
        let mut blur = WindowBlurRadius::default();
        blur.override_with(Animated::fixed(Value::number(500.0)), WM, 0.0);
        assert_eq!(blur.at(0.0, WM), LARGEST_BLUR_RADIUS);
    }
}
