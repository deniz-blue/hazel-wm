use crate::core::animation::value::Value;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pub stiffness: f64,
    pub damping_ratio: f64,
}

impl Default for Spring {
    fn default() -> Self {
        Self { stiffness: 400.0, damping_ratio: 1.0 }
    }
}

const SETTLE_FRACTION: f64 = 1e-3;
const LONGEST_SPRING_MS: f64 = 60_000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpringMotion {
    pub spring: Spring,
    pub target: Value,
    pub start: Value,
    pub start_velocity_per_ms: Value,
    pub start_ms: f64,
}

impl SpringMotion {
    fn angular_frequency_per_ms(&self) -> f64 {
        self.spring.stiffness.sqrt() / 1000.0
    }

    fn displacement_at(&self, displacement: f64, velocity: f64, elapsed: f64) -> f64 {
        let omega = self.angular_frequency_per_ms();
        let zeta = self.spring.damping_ratio;
        if (zeta - 1.0).abs() < 1e-6 {
            return (-omega * elapsed).exp() * (displacement + (velocity + omega * displacement) * elapsed);
        }
        if zeta < 1.0 {
            let damped = omega * (1.0 - zeta * zeta).sqrt();
            let decay = (-zeta * omega * elapsed).exp();
            return decay
                * (displacement * (damped * elapsed).cos()
                    + (velocity + zeta * omega * displacement) / damped * (damped * elapsed).sin());
        }
        let root = (zeta * zeta - 1.0).sqrt();
        let (fast, slow) = (-omega * (zeta + root), -omega * (zeta - root));
        let slow_weight = (velocity - fast * displacement) / (slow - fast);
        let fast_weight = displacement - slow_weight;
        fast_weight * (fast * elapsed).exp() + slow_weight * (slow * elapsed).exp()
    }

    fn settle_tolerance(&self) -> f64 {
        let displacement = self.start.map(&self.target, |start, target| start - target).largest_component();
        let speed = self.start_velocity_per_ms.largest_component() / self.angular_frequency_per_ms();
        SETTLE_FRACTION * displacement.max(speed).max(1.0)
    }

    fn raw_value_at(&self, time_ms: f64) -> Value {
        let elapsed = (time_ms - self.start_ms).max(0.0);
        let displacement = self.start.map(&self.target, |start, target| start - target);
        let moved = displacement.map(&self.start_velocity_per_ms, |x, v| self.displacement_at(x, v, elapsed));
        self.target.map(&moved, |target, offset| target + offset)
    }

    pub fn settled(&self, time_ms: f64) -> bool {
        if time_ms - self.start_ms > LONGEST_SPRING_MS {
            return true;
        }
        let step = 1.0;
        let here = self.raw_value_at(time_ms);
        let next = self.raw_value_at(time_ms + step);
        let tolerance = self.settle_tolerance();
        let offset = here.map(&self.target, |value, target| value - target).largest_component();
        let speed = next.map(&here, |later, now| later - now).largest_component() / step;
        offset < tolerance && speed < tolerance * self.angular_frequency_per_ms()
    }

    pub fn value_at(&self, time_ms: f64) -> Value {
        if self.settled(time_ms) { self.target } else { self.raw_value_at(time_ms) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn motion(spring: Spring, start: f64, velocity: f64) -> SpringMotion {
        SpringMotion {
            spring,
            target: Value::number(100.0),
            start: Value::number(start),
            start_velocity_per_ms: Value::number(velocity),
            start_ms: 0.0,
        }
    }

    fn settle_time(motion: &SpringMotion) -> f64 {
        (0..60_000).map(f64::from).find(|&t| motion.settled(t)).unwrap()
    }

    #[test]
    fn springs_settle_on_the_target_for_every_damping() {
        for damping_ratio in [0.3, 1.0, 2.5] {
            let motion = motion(Spring { stiffness: 400.0, damping_ratio }, 0.0, 0.0);
            let settled_at = settle_time(&motion);
            assert!(settled_at < 3000.0, "damping {damping_ratio} took {settled_at} ms");
            assert_eq!(motion.value_at(settled_at).as_number(), 100.0);
            assert!(!motion.settled(settled_at / 2.0));
        }
    }

    #[test]
    fn an_underdamped_spring_overshoots_and_a_critical_one_does_not() {
        let bouncy = motion(Spring { stiffness: 400.0, damping_ratio: 0.3 }, 0.0, 0.0);
        let critical = motion(Spring::default(), 0.0, 0.0);
        let peak = |m: &SpringMotion| (0..2000).map(|t| m.value_at(f64::from(t)).as_number()).fold(0.0, f64::max);
        assert!(peak(&bouncy) > 120.0);
        assert!(peak(&critical) <= 100.0);
    }

    #[test]
    fn the_start_velocity_is_kept_at_release() {
        let motion = motion(Spring::default(), 0.0, 2.0);
        let early = motion.value_at(1.0).as_number();
        assert!((early - 2.0).abs() < 0.1, "moved {early} in the first millisecond");
    }

    #[test]
    fn a_spring_already_at_rest_on_its_target_is_settled() {
        assert!(motion(Spring::default(), 100.0, 0.0).settled(0.0));
    }
}
