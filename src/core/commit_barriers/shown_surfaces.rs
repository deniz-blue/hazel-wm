use smithay::{
    desktop::{Window, layer_map_for_output},
    output::Output,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::IsAlive,
    wayland::compositor::{SurfaceData, TraversalAction, with_surface_tree_downward},
};

use crate::core::{compositor::HazelCompositor, output::is_output_drawn};

fn visit_surface_tree(surface: &WlSurface, visit: &mut impl FnMut(&WlSurface, &SurfaceData)) {
    with_surface_tree_downward(surface, (), |_, _, ()| TraversalAction::DoChildren(()), |surface, states, ()| visit(surface, states), |_, _, ()| true);
}

impl HazelCompositor {
    fn output_showing_most_of(&self, window: &Window) -> Option<Output> {
        let drawn = self.drawn_box(window);
        let covered = self.space.outputs().filter(|output| is_output_drawn(output)).filter_map(|output| {
            let overlap = self.drawn_output_area(output)?.to_f64().intersection(drawn)?;
            Some((overlap.size.w * overlap.size.h, output))
        });
        covered.filter(|(area, _)| *area > 0.0).max_by(|(a, _), (b, _)| a.total_cmp(b)).map(|(_, output)| output.clone())
    }

    pub fn for_each_surface_shown_on(&self, output: &Output, mut visit: impl FnMut(&WlSurface, &SurfaceData)) {
        if !is_output_drawn(output) {
            return;
        }
        for surface in self.pointer_surfaces_on(output) {
            visit_surface_tree(surface, &mut visit);
        }
        if self.session_lock.is_active() {
            if let Some(lock_surface) = self.session_lock.surface_on(output) {
                visit_surface_tree(lock_surface.wl_surface(), &mut visit);
            }
            return;
        }
        for window in self.space.elements().filter(|window| self.output_showing_most_of(window).as_ref() == Some(output)) {
            window.with_surfaces(&mut visit);
        }
        for window in self.windows_only_in_pictures() {
            window.with_surfaces(&mut visit);
        }
        for layer in layer_map_for_output(output).layers().filter(|layer| IsAlive::alive(*layer)) {
            layer.with_surfaces(&mut visit);
        }
    }
}
