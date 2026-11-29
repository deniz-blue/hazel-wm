use crate::core::animation::{
    animated::{Animated, Motion},
    easing::Easing,
    property::AnimatedProperty,
    spring::Spring,
    value::Value,
};

fn spring_to(target: f64) -> Animated {
    Animated::new(Motion::Spring { target: Value::number(target), spring: Spring::default(), released: None })
}

fn tween_to(target: f64, duration_ms: f64) -> Animated {
    Animated::new(Motion::Tween { target: Value::number(target), duration_ms, easing: Easing::Linear, start: None })
}

fn number_at(property: &AnimatedProperty, time_ms: f64) -> f64 {
    property.drawn(time_ms, Value::number(0.0)).as_number()
}

#[test]
fn an_animation_starts_from_the_drawn_value_when_assigned() {
    let mut property = AnimatedProperty::default();
    property.assign(Animated::fixed(Value::number(50.0)), Value::number(0.0), 0.0);
    property.assign(tween_to(150.0, 100.0), Value::number(0.0), 1000.0);
    assert_eq!(number_at(&property, 1000.0), 50.0);
    assert_eq!(number_at(&property, 1050.0), 100.0);
    assert_eq!(number_at(&property, 1100.0), 150.0);
}

#[test]
fn an_interrupted_spring_keeps_its_position_and_velocity() {
    let mut property = AnimatedProperty::default();
    property.assign(spring_to(1000.0), Value::number(0.0), 0.0);
    let before = number_at(&property, 100.0);
    let speed_before = number_at(&property, 101.0) - before;
    assert!(speed_before > 1.0);

    property.assign(spring_to(-1000.0), Value::number(0.0), 100.0);
    let after = number_at(&property, 100.0);
    let speed_after = number_at(&property, 101.0) - after;
    assert!((after - before).abs() < 1e-9, "jumped from {before} to {after}");
    assert!((speed_after - speed_before).abs() < 0.2 * speed_before, "speed {speed_before} became {speed_after}");
}

#[test]
fn a_value_not_assigned_yet_reads_as_its_target() {
    let spring = spring_to(10.0);
    assert_eq!(spring.value_at(5.0).as_number(), 10.0);
    assert!(spring.settled(5.0));
}

#[test]
fn a_value_assigned_twice_keeps_its_first_start() {
    let shared = tween_to(100.0, 100.0);
    let (mut first, mut second) = (AnimatedProperty::default(), AnimatedProperty::default());
    first.assign(shared.clone(), Value::number(0.0), 0.0);
    second.assign(shared.clone(), Value::number(80.0), 50.0);
    assert_eq!(number_at(&second, 50.0), 50.0);
    assert_eq!(shared.value_at(50.0).as_number(), 50.0);
}

#[test]
fn a_throttled_value_moves_in_steps_and_lands_on_the_target() {
    let throttled = Animated::new(Motion::Throttle { inner: tween_to(100.0, 1000.0), interval_ms: 250.0, start_ms: None });
    let mut property = AnimatedProperty::default();
    property.assign(throttled, Value::number(0.0), 0.0);
    let mut distinct: Vec<f64> = Vec::new();
    for frame in 0..=70 {
        let value = number_at(&property, f64::from(frame) * 16.0);
        if distinct.last() != Some(&value) {
            distinct.push(value);
        }
    }
    assert_eq!(distinct, [0.0, 25.0, 50.0, 75.0, 100.0]);
}

#[test]
fn a_delayed_value_holds_still_then_moves() {
    let delayed = Animated::new(Motion::Delay { inner: tween_to(100.0, 100.0), delay_ms: 200.0 });
    let mut property = AnimatedProperty::default();
    property.assign(delayed, Value::number(0.0), 0.0);
    assert_eq!(number_at(&property, 150.0), 0.0);
    assert!(!property.settled(150.0));
    assert_eq!(number_at(&property, 250.0), 50.0);
    assert!(property.settled(300.0));
}

#[test]
fn mix_blends_two_values_by_an_animated_amount() {
    let mix = Animated::new(Motion::Mix {
        from: Animated::fixed(Value::number(0.0)),
        to: Animated::fixed(Value::number(200.0)),
        amount: tween_to(1.0, 100.0),
    });
    let mut property = AnimatedProperty::default();
    property.assign(mix.clone(), Value::number(0.0), 0.0);
    assert_eq!(number_at(&property, 25.0), 50.0);
    assert_eq!(mix.target().as_number(), 200.0);
    assert!(property.settled(100.0));
}
