use smithay::{
    desktop::{Window, WindowSurfaceType},
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point, Rectangle, Size},
};

use crate::{
    animation::{
        animated::{Animated, Motion},
        value::Value,
    },
    compositor::state::HazelCompositor,
    render::corner_cutout::CornerRadius,
    window::{
        properties::{point_in_window, window_properties},
        shell_window::ShellWindow,
        stacking::RelativeToTopLayer,
    },
};

impl HazelCompositor {
    pub fn window_position_animation(&self, window: &Window) -> Animated {
        let animation = window_properties(window).borrow().position.animation();
        animation.unwrap_or_else(|| Animated::fixed(Value::point(self.window_location(window).to_f64())))
    }

    pub fn window_draw_size_animation(&self, window: &Window) -> Animated {
        let animation = window_properties(window).borrow().draw_size.animation();
        animation.unwrap_or_else(|| Animated::fixed(Value::size(window.geometry().size.to_f64())))
    }

    pub fn window_area_animation(&self, window: &Window) -> Animated {
        let (position, size) = (self.window_position_animation(window), self.window_draw_size_animation(window));
        match (position.containing_rect(), size.containing_rect()) {
            (Some(rect_of_position), Some(rect_of_size)) if rect_of_position.is_same(&rect_of_size) => rect_of_position,
            _ => Animated::new(Motion::RectOf { position, size }),
        }
    }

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

    pub fn drawn_blur_radius(&self, window: &Window) -> f64 {
        window_properties(window).borrow().blur_radius.at(self.frame_clock.now_ms(), self.blur.radius)
    }

    pub fn drawn_box(&self, window: &Window) -> Rectangle<f64, Logical> {
        Rectangle::new(self.drawn_position(window), self.drawn_size(window))
    }

    fn input_box(&self, window: &Window) -> Option<Rectangle<f64, Logical>> {
        (!window_properties(window).borrow().click_through).then(|| self.drawn_box(window))
    }

    fn surface_under(&self, pos: Point<f64, Logical>) -> Option<(Window, WlSurface, Point<f64, Logical>)> {
        self.surface_under_windows(pos, RelativeToTopLayer::Above).or_else(|| self.surface_under_windows(pos, RelativeToTopLayer::Below))
    }

    pub fn surface_under_windows(&self, pos: Point<f64, Logical>, side: RelativeToTopLayer) -> Option<(Window, WlSurface, Point<f64, Logical>)> {
        let mut front_first = self.space.elements().rev().filter(|window| self.relative_to_top_layer(window) == side);
        front_first.find_map(|window| self.surface_under_window(window, pos).map(|(surface, origin)| (window.clone(), surface, origin)))
    }

    pub fn surface_under_window(&self, window: &Window, pos: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        let input_box = self.input_box(window)?;
        let in_window = point_in_window(input_box, window.geometry(), pos)?;
        let corner_radius = self.drawn_corner_radius(window);
        let reachable = if corner_radius.cuts_away(input_box, pos) { WindowSurfaceType::POPUP } else { WindowSurfaceType::ALL };
        let (surface, surface_location) = window.surface_under(in_window, reachable)?;
        // smithay gives the client `pos - origin` as the surface-local point.
        let origin = pos - (in_window - surface_location.to_f64());
        Some((surface, origin))
    }

    pub fn window_under(&self, pos: Point<f64, Logical>) -> Option<Window> {
        if self.session_lock.is_active() {
            return None;
        }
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
