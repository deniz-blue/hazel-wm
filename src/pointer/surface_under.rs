use smithay::{
    desktop::{WindowSurfaceType, layer_map_for_output},
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point},
    wayland::shell::wlr_layer::Layer,
};

use crate::{compositor::state::HazelCompositor, window::stacking::RelativeToTopLayer};

impl HazelCompositor {
    pub(super) fn layer_under(&self, pos: Point<f64, Logical>, layers: &[Layer]) -> Option<(WlSurface, Point<f64, Logical>)> {
        self.space.outputs().find_map(|output| {
            let view = self.drawn_view_of(output)?;
            let local = view.screen_point_of(pos);
            if local.x < 0.0 || local.y < 0.0 || local.x > f64::from(view.screen_size.w) || local.y > f64::from(view.screen_size.h) {
                return None;
            }
            let map = layer_map_for_output(output);
            let mut front_first = layers.iter().flat_map(|layer| map.layers_on(*layer).rev());
            front_first.find_map(|layer_surface| {
                let layer_geo = map.layer_geometry(layer_surface).unwrap_or_default();
                let (surface, location) = layer_surface.surface_under(local - layer_geo.loc.to_f64(), WindowSurfaceType::ALL)?;
                Some((surface, pos - local + (location + layer_geo.loc).to_f64()))
            })
        })
    }

    pub fn input_under(&self, pos: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        if self.session_lock.is_active() {
            return self.session_lock.surface_at(pos, |output| self.drawn_view_of(output));
        }
        let window_surface = |side| self.surface_under_windows(pos, side).map(|(_, surface, location)| (surface, location));
        self.layer_under(pos, &[Layer::Overlay])
            .or_else(|| window_surface(RelativeToTopLayer::Above))
            .or_else(|| self.layer_under(pos, &[Layer::Top]))
            .or_else(|| window_surface(RelativeToTopLayer::Below))
            .or_else(|| self.layer_under(pos, &[Layer::Bottom, Layer::Background]))
    }
}
