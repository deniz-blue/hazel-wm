use smithay::{
    desktop::Window,
    utils::{Logical, Rectangle, Size},
};

use crate::{
    animation::{
        animated::{Animated, Motion},
        property::AnimatedProperty,
        value::{RectPart, Value, ValueKind},
    },
    compositor::state::HazelCompositor,
    window::{properties::window_properties, shell_window::ShellWindow},
};

impl HazelCompositor {
    fn knows_window(&self, window: &Window) -> bool {
        self.windows().any(|known| known == window)
    }

    pub fn set_window_position(&mut self, window: &Window, position: Animated) {
        let resting = Value::point(self.window_location(window).to_f64());
        let target = position.target().as_point().to_i32_round();
        window_properties(window).borrow_mut().position.assign(position, resting, self.frame_clock.now_ms());
        if self.knows_window(window) {
            self.place_window(window, target);
        }
    }

    pub fn set_window_client_size(&self, window: &Window, size: Animated) {
        let mut properties = window_properties(window).borrow_mut();
        if size.is_fixed() {
            properties.client_size.stop();
            window.set_requested_size(Some(size.target().as_size().to_i32_round()));
            return;
        }
        let resting = window.requested_size().unwrap_or_else(|| window.geometry().size);
        properties.client_size.assign(size, resting, self.frame_clock.now_ms());
    }

    pub fn stop_window_client_size(&self, window: &Window) {
        window_properties(window).borrow_mut().client_size.stop();
        window.set_requested_size(None);
    }

    pub fn set_window_draw_size(&self, window: &Window, size: Option<Animated>) {
        let resting = Value::size(self.drawn_size(window));
        let mut properties = window_properties(window).borrow_mut();
        match size {
            Some(size) => properties.draw_size.assign(size, resting, self.frame_clock.now_ms()),
            None => properties.draw_size.clear(),
        }
    }

    pub fn set_window_area(&mut self, window: &Window, area: &Animated) {
        let now_ms = self.frame_clock.now_ms();
        let drawn = Value::rect_of(&Value::point(self.drawn_position(window)), &Value::size(self.drawn_size(window)));
        let velocity = {
            let properties = window_properties(window).borrow();
            Value::rect_of(&properties.position.velocity_at(now_ms, ValueKind::Point), &properties.draw_size.velocity_at(now_ms, ValueKind::Size))
        };
        area.start_once(drawn, velocity, now_ms);
        let part = |part| Animated::new(Motion::PartOfRect { rect: area.clone(), part });
        self.set_window_position(window, part(RectPart::Position));
        self.set_window_draw_size(window, Some(part(RectPart::Size)));
    }

    pub fn set_window_opacity(&self, window: &Window, opacity: Animated) {
        let now_ms = self.frame_clock.now_ms();
        window_properties(window).borrow_mut().opacity.assign(opacity, Value::number(1.0), now_ms);
    }

    pub fn set_window_corner_radius(&self, window: &Window, radius: Option<[Animated; 4]>) {
        let now_ms = self.frame_clock.now_ms();
        let mut properties = window_properties(window).borrow_mut();
        match radius {
            Some(corners) => {
                for (property, corner) in properties.corner_radius.iter_mut().zip(corners) {
                    property.assign(corner, Value::number(0.0), now_ms);
                }
            }
            None => properties.corner_radius.iter_mut().for_each(AnimatedProperty::clear),
        }
    }

    pub fn set_window_blur_radius(&self, window: &Window, radius: Option<Animated>) {
        let now_ms = self.frame_clock.now_ms();
        let mut properties = window_properties(window).borrow_mut();
        match radius {
            Some(radius) => properties.blur_radius.override_with(radius, self.blur.radius, now_ms),
            None => properties.blur_radius.follow_wm(self.blur.radius, now_ms),
        }
    }

    pub fn set_window_click_through(&self, window: &Window, click_through: bool) {
        window_properties(window).borrow_mut().click_through = click_through;
    }

    pub fn pin_drawn_box(&self, window: &Window, last_size: Size<i32, Logical>) {
        let drawn = Rectangle::new(self.drawn_position(window), last_size.to_f64());
        let now_ms = self.frame_clock.now_ms();
        let mut properties = window_properties(window).borrow_mut();
        if !properties.position.is_set() {
            properties.position.assign(Animated::fixed(Value::point(drawn.loc)), Value::point(drawn.loc), now_ms);
        }
        if !properties.draw_size.is_set() {
            properties.draw_size.assign(Animated::fixed(Value::size(drawn.size)), Value::size(drawn.size), now_ms);
        }
    }
}
