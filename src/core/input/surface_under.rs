use smithay::{
    desktop::{WindowSurfaceType, layer_map_for_output},
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point},
    wayland::shell::wlr_layer::Layer,
};

use crate::core::{compositor::HazelCompositor, window::stacking::RelativeToTopLayer};

impl HazelCompositor {
    fn layer_under(&self, pos: Point<f64, Logical>, layers: &[Layer]) -> Option<(WlSurface, Point<f64, Logical>)> {
        for output in self.space.outputs() {
            let geo = self.drawn_output_area(output)?;
            let local = pos - geo.loc.to_f64();
            if local.x < 0.0 || local.y < 0.0 || local.x > f64::from(geo.size.w) || local.y > f64::from(geo.size.h) {
                continue;
            }
            let map = layer_map_for_output(output);
            for layer in layers {
                if let Some(layer_surface) = map.layer_under(*layer, local) {
                    let layer_geo = map.layer_geometry(layer_surface).unwrap_or_default();
                    if let Some((s, p)) = layer_surface.surface_under(local - layer_geo.loc.to_f64(), WindowSurfaceType::ALL) {
                        return Some((s, (p + layer_geo.loc + geo.loc).to_f64()));
                    }
                }
            }
        }
        None
    }

    pub fn input_under(&self, pos: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        if self.session_lock.is_active() {
            return self.session_lock.surface_at(pos, |output| self.drawn_output_area(output));
        }
        let window_surface = |side| self.surface_under_windows(pos, side).map(|(_, surface, location)| (surface, location));
        self.layer_under(pos, &[Layer::Overlay])
            .or_else(|| window_surface(RelativeToTopLayer::Above))
            .or_else(|| self.layer_under(pos, &[Layer::Top]))
            .or_else(|| window_surface(RelativeToTopLayer::Below))
            .or_else(|| self.layer_under(pos, &[Layer::Bottom, Layer::Background]))
    }
}
