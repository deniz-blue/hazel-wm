use smithay::{
    desktop::{Window, WindowSurfaceType},
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point, Rectangle, Size},
};

use crate::core::{
    animation::value::Value,
    compositor::HazelCompositor,
    corner_cutout::CornerRadius,
    shell_window::ShellWindow,
    window_properties::{InputMode, point_in_window, window_properties},
};

impl HazelCompositor {
    pub fn drawn_position(&self, window: &Window) -> Point<f64, Logical> {
        let resting = Value::point(self.window_location(window).to_f64());
        window_properties(window).borrow().position.drawn(self.frame_clock.now_ms(), resting).as_point()
    }

    pub fn drawn_size(&self, window: &Window) -> Size<f64, Logical> {
        let resting = Value::size(window.geometry().size.to_f64());
        window_properties(window).borrow().draw_size.drawn(self.frame_clock.now_ms(), resting).as_size()
    }

    pub fn drawn_opacity(&self, window: &Window) -> f64 {
        let opacity = window_properties(window).borrow().opacity.drawn(self.frame_clock.now_ms(), Value::number(1.0));
        opacity.as_number().clamp(0.0, 1.0)
    }

    pub fn drawn_corner_radius(&self, window: &Window) -> CornerRadius {
        window_properties(window).borrow().corner_radius_at(self.frame_clock.now_ms())
    }

    pub fn drawn_box(&self, window: &Window) -> Rectangle<f64, Logical> {
        Rectangle::new(self.drawn_position(window), self.drawn_size(window))
    }

    pub fn input_box(&self, window: &Window) -> Option<Rectangle<f64, Logical>> {
        let properties = window_properties(window).borrow();
        match properties.input_mode {
            InputMode::Drawn => Some(self.drawn_box(window)),
            InputMode::Target => Some(Rectangle::new(
                self.window_location(window).to_f64(),
                window.geometry().size.to_f64(),
            )),
            InputMode::Region => {
                let resting = Value::rect(self.drawn_box(window));
                Some(properties.input_region.drawn(self.frame_clock.now_ms(), resting).as_rect())
            }
            InputMode::Disabled => None,
        }
    }

    /// smithay gives the client `pos - origin` as the surface-local point.
    pub fn surface_under(&self, pos: Point<f64, Logical>) -> Option<(Window, WlSurface, Point<f64, Logical>)> {
        self.space.elements().rev().find_map(|window| {
            let input_box = self.input_box(window)?;
            let in_window = point_in_window(input_box, window.geometry(), pos)?;
            let corner_radius = self.drawn_corner_radius(window);
            let reachable = if corner_radius.cuts_away(input_box, pos) { WindowSurfaceType::POPUP } else { WindowSurfaceType::ALL };
            let (surface, surface_location) = window.surface_under(in_window, reachable)?;
            let origin = pos - (in_window - surface_location.to_f64());
            Some((window.clone(), surface, origin))
        })
    }

    pub fn window_under(&self, pos: Point<f64, Logical>) -> Option<Window> {
        self.surface_under(pos).map(|(window, _, _)| window)
    }

    pub fn send_animated_client_sizes(&self) {
        let now_ms = self.frame_clock.now_ms();
        for window in self.windows() {
            let size = window_properties(window).borrow_mut().client_size.size_to_send(now_ms);
            if let Some(size) = size {
                window.set_requested_size(Some(size));
            }
        }
    }
}
