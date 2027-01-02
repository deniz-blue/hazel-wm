use smithay::{
    desktop::{LayerSurface, Window, layer_map_for_output},
    output::Output,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::IsAlive,
    wayland::compositor::{SurfaceData, TraversalAction, with_surface_tree_downward},
};

use crate::{compositor::state::HazelCompositor, output::is_output_drawn};

pub enum ShownOnOutput<'a> {
    Window(&'a Window),
    Layer(&'a LayerSurface),
    SurfaceTree(&'a WlSurface),
}

impl ShownOnOutput<'_> {
    pub fn with_surfaces(&self, visit: &mut impl FnMut(&WlSurface, &SurfaceData)) {
        match self {
            Self::Window(window) => window.with_surfaces(visit),
            Self::Layer(layer) => layer.with_surfaces(visit),
            Self::SurfaceTree(root) => {
                with_surface_tree_downward(root, (), |_, _, ()| TraversalAction::DoChildren(()), |surface, states, ()| visit(surface, states), |_, _, ()| true);
            }
        }
    }
}

impl HazelCompositor {
    fn output_showing_most_of(&self, window: &Window) -> Option<Output> {
        let drawn = self.drawn_box(window);
        let covered = self.space.outputs().filter(|output| is_output_drawn(output)).filter_map(|output| {
            let overlap = self.drawn_view_of(output)?.area.intersection(drawn)?;
            Some((overlap.size.w * overlap.size.h, output))
        });
        covered.filter(|(area, _)| *area > 0.0).max_by(|(a, _), (b, _)| a.total_cmp(b)).map(|(_, output)| output.clone())
    }

    pub fn for_each_shown_on(&self, output: &Output, mut visit: impl FnMut(ShownOnOutput)) {
        if !is_output_drawn(output) {
            return;
        }
        for surface in self.pointer_surfaces_on(output) {
            visit(ShownOnOutput::SurfaceTree(surface));
        }
        if self.session_lock.is_active() {
            if let Some(lock_surface) = self.session_lock.surface_on(output) {
                visit(ShownOnOutput::SurfaceTree(lock_surface.wl_surface()));
            }
            return;
        }
        let captured = self.windows_being_captured();
        let is_paced_here = |window: &&Window| match self.output_showing_most_of(window) {
            Some(showing) => &showing == output,
            None => captured.contains(window),
        };
        for window in self.space.elements().filter(is_paced_here) {
            visit(ShownOnOutput::Window(window));
        }
        for window in &self.hidden_windows_still_shown() {
            visit(ShownOnOutput::Window(window));
        }
        for layer in layer_map_for_output(output).layers().filter(|layer| IsAlive::alive(*layer)) {
            visit(ShownOnOutput::Layer(layer));
        }
    }

    pub fn for_each_surface_shown_on(&self, output: &Output, mut visit: impl FnMut(&WlSurface, &SurfaceData)) {
        self.for_each_shown_on(output, |shown| shown.with_surfaces(&mut visit));
    }
}
