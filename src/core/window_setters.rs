use smithay::{
    desktop::Window,
    utils::{Logical, Rectangle, Size},
};

use crate::core::{
    animation::{animated::Animated, property::AnimatedProperty, value::Value},
    compositor::HazelCompositor,
    shell_window::ShellWindow,
    window_properties::{InputMode, window_properties},
};

pub enum InputSetting {
    Mode(InputMode),
    Region(Animated),
}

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

    pub fn set_window_input(&self, window: &Window, setting: InputSetting) {
        let input_box = self.input_box(window).unwrap_or_else(|| self.drawn_box(window));
        let mut properties = window_properties(window).borrow_mut();
        match setting {
            InputSetting::Mode(mode) => properties.input_mode = mode,
            InputSetting::Region(region) => {
                properties.input_mode = InputMode::Region;
                properties.input_region.assign(region, Value::rect(input_box), self.frame_clock.now_ms());
            }
        }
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
