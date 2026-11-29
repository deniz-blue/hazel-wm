use std::cell::RefCell;

use smithay::{
    desktop::Window,
    utils::{Logical, Point, Rectangle, Size},
};

use crate::core::{
    animation::{
        animated::Animated,
        property::AnimatedProperty,
        value::{Value, ValueKind},
    },
    corner_cutout::CornerRadius,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputMode {
    #[default]
    Drawn,
    Target,
    Region,
    Disabled,
}

#[derive(Debug, Default)]
pub struct AnimatedClientSize {
    property: AnimatedProperty,
    last_sent: Option<Size<i32, Logical>>,
}

impl AnimatedClientSize {
    pub fn assign(&mut self, animation: Animated, resting: Size<i32, Logical>, now_ms: f64) {
        self.property.assign(animation, Value::size(resting.to_f64()), now_ms);
        self.last_sent.get_or_insert(resting);
    }

    pub fn stop(&mut self) {
        self.property = AnimatedProperty::default();
        self.last_sent = None;
    }

    pub fn animation(&self) -> Option<Animated> {
        self.property.animation()
    }

    pub fn is_running(&self) -> bool {
        self.property.is_set()
    }

    pub fn size_to_send(&mut self, now_ms: f64) -> Option<Size<i32, Logical>> {
        if !self.property.is_set() {
            return None;
        }
        let size = self.property.drawn(now_ms, Value::zero(ValueKind::Size)).as_size().to_i32_round();
        let changed = self.last_sent != Some(size);
        self.last_sent = Some(size);
        if self.property.settled(now_ms) {
            self.stop();
        }
        changed.then_some(size)
    }

    pub fn assignments(&self) -> u64 {
        self.property.assignments()
    }
}

#[derive(Debug, Default)]
pub struct WindowProperties {
    pub position: AnimatedProperty,
    pub client_size: AnimatedClientSize,
    pub draw_size: AnimatedProperty,
    pub opacity: AnimatedProperty,
    pub input_mode: InputMode,
    pub input_region: AnimatedProperty,
    pub corner_radius: [AnimatedProperty; 4],
}

impl WindowProperties {
    pub fn assignments(&self) -> u64 {
        self.position.assignments()
            + self.client_size.assignments()
            + self.draw_size.assignments()
            + self.opacity.assignments()
            + self.input_region.assignments()
            + self.corner_radius.iter().map(AnimatedProperty::assignments).sum::<u64>()
    }

    pub fn settled(&self, now_ms: f64) -> bool {
        self.position.settled(now_ms)
            && !self.client_size.is_running()
            && self.draw_size.settled(now_ms)
            && self.opacity.settled(now_ms)
            && self.corner_radius.iter().all(|corner| corner.settled(now_ms))
    }

    pub fn corner_radius_at(&self, now_ms: f64) -> CornerRadius {
        let [top_left, top_right, bottom_right, bottom_left] =
            self.corner_radius.each_ref().map(|corner| corner.drawn(now_ms, Value::number(0.0)).as_number().max(0.0));
        CornerRadius { top_left, top_right, bottom_right, bottom_left }
    }
}

pub fn window_properties(window: &Window) -> &RefCell<WindowProperties> {
    window.user_data().get_or_insert(RefCell::<WindowProperties>::default)
}

pub fn point_in_window(
    input_box: Rectangle<f64, Logical>,
    geometry: Rectangle<i32, Logical>,
    point: Point<f64, Logical>,
) -> Option<Point<f64, Logical>> {
    if input_box.size.w <= 0.0 || input_box.size.h <= 0.0 {
        return None;
    }
    let scale_x = f64::from(geometry.size.w) / input_box.size.w;
    let scale_y = f64::from(geometry.size.h) / input_box.size.h;
    let offset = point - input_box.loc;
    Some(geometry.loc.to_f64() + Point::new(offset.x * scale_x, offset.y * scale_y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::animation::{animated::Motion, easing::Easing, spring::Spring};

    #[test]
    fn input_maps_coordinates_through_the_drawn_offset_and_scale() {
        let drawn = Rectangle::new(Point::new(100.0, 50.0), Size::new(200.0, 100.0));
        let geometry = Rectangle::new(Point::new(10, 20), Size::new(400, 400));
        let mapped = point_in_window(drawn, geometry, Point::new(150.0, 75.0)).unwrap();
        assert_eq!(mapped, Point::new(110.0, 120.0));
        let corner = point_in_window(drawn, geometry, Point::new(300.0, 150.0)).unwrap();
        assert_eq!(corner, Point::new(410.0, 420.0));
    }

    #[test]
    fn an_empty_input_box_takes_no_input() {
        let empty = Rectangle::new(Point::new(0.0, 0.0), Size::new(0.0, 10.0));
        assert_eq!(point_in_window(empty, Rectangle::from_size((10, 10).into()), Point::new(0.0, 0.0)), None);
    }

    fn sends_over(client_size: &mut AnimatedClientSize, frames: u32) -> Vec<Size<i32, Logical>> {
        (0..frames).filter_map(|frame| client_size.size_to_send(f64::from(frame) * 1000.0 / 60.0)).collect()
    }

    #[test]
    fn a_throttled_size_is_sent_at_most_once_per_interval_plus_the_final_one() {
        let spring = Animated::new(Motion::Spring {
            target: Value::size(Size::new(1000.0, 800.0)),
            spring: Spring::default(),
            released: None,
        });
        let throttled = Animated::new(Motion::Throttle { inner: spring.clone(), interval_ms: 100.0, start_ms: None });
        let mut client_size = AnimatedClientSize::default();
        client_size.assign(throttled, Size::new(200, 200), 0.0);
        let sent = sends_over(&mut client_size, 300);
        let settled_at = (0..5000).map(f64::from).find(|&t| spring.settled(t)).unwrap();
        let allowed = (settled_at / 100.0).ceil() as usize + 1;
        assert!(sent.len() <= allowed, "{} configures for a {settled_at} ms spring", sent.len());
        assert!(sent.len() >= 3);
        assert_eq!(sent.last(), Some(&Size::new(1000, 800)));
        assert!(!client_size.is_running());
    }

    #[test]
    fn an_unthrottled_size_is_sent_every_frame_it_changes() {
        let tween = Animated::new(Motion::Tween {
            target: Value::size(Size::new(500.0, 500.0)),
            duration_ms: 100.0,
            easing: Easing::Linear,
            start: None,
        });
        let mut client_size = AnimatedClientSize::default();
        client_size.assign(tween, Size::new(200, 200), 0.0);
        let sent = sends_over(&mut client_size, 30);
        assert_eq!(sent.len(), 6);
        assert_eq!(sent.last(), Some(&Size::new(500, 500)));
    }
}
