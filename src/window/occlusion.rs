use smithay::{
    backend::renderer::utils::with_renderer_surface_state,
    desktop::Window,
    utils::{Logical, Rectangle, Scale},
    wayland::seat::WaylandFocus,
};

use crate::{compositor::state::HazelCompositor, output::is_output_drawn, window::stacking::RelativeToTopLayer};

impl HazelCompositor {
    pub fn is_window_completely_covered(&self, window: &Window) -> bool {
        if self.windows_in_pictures_or_captured().contains(window) {
            return false;
        }
        let drawn = self.drawn_box(window);
        let on_screen = self
            .space
            .outputs()
            .filter(|output| is_output_drawn(output))
            .filter_map(|output| self.drawn_view_of(output)?.area.intersection(drawn))
            .map(Rectangle::to_i32_round);
        let in_front = [RelativeToTopLayer::Above, RelativeToTopLayer::Below]
            .into_iter()
            .flat_map(|side| self.windows_front_first(side))
            .take_while(|other| *other != window);
        Rectangle::subtract_rects_many(on_screen, in_front.flat_map(|other| self.opaque_boxes_of(other))).is_empty()
    }

    fn opaque_boxes_of(&self, window: &Window) -> Vec<Rectangle<i32, Logical>> {
        if self.drawn_opacity(window) < 1.0 || !self.drawn_corner_radius(window).is_square() {
            return vec![];
        }
        let Some(surface) = window.wl_surface() else {
            return vec![];
        };
        let (drawn, geometry) = (self.drawn_box(window), window.geometry());
        let stretch = Scale { x: drawn.size.w / f64::from(geometry.size.w), y: drawn.size.h / f64::from(geometry.size.h) };
        let opaque = with_renderer_surface_state(&surface, |state| state.opaque_regions().map(<[_]>::to_vec)).flatten().unwrap_or_default();
        opaque
            .into_iter()
            .filter_map(|region| region.intersection(geometry))
            .map(|region| {
                let from_corner = (region.loc - geometry.loc).to_f64().upscale(stretch);
                Rectangle::new(drawn.loc + from_corner, region.size.to_f64().upscale(stretch)).to_i32_round()
            })
            .collect()
    }
}
