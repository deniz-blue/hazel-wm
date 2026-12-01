use smithay::{
    desktop::{WindowSurfaceType, layer_map_for_output},
    output::Output,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    wayland::{
        compositor::{TraversalAction, with_states, with_surface_tree_downward},
        fractional_scale::{FractionalScaleHandler, with_fractional_scale},
    },
};

use crate::core::{Hazel, compositor::HazelCompositor, window::shell_window::ShellWindow};

impl FractionalScaleHandler for Hazel {
    fn new_fractional_scale(&mut self, surface: WlSurface) {
        let scale = self.compositor.preferred_scale_for(&surface);
        with_states(&surface, |states| {
            with_fractional_scale(states, |state| state.set_preferred_scale(scale));
        });
    }
}

impl HazelCompositor {
    pub fn preferred_scale_for(&self, surface: &WlSurface) -> f64 {
        let output = self
            .window_of_surface(surface)
            .and_then(|window| self.output_of_window(&window))
            .or_else(|| self.layer_output_of_surface(surface))
            .or_else(|| self.space.outputs().next().cloned());
        output.map_or(1.0, |output| output.current_scale().fractional_scale())
    }

    fn layer_output_of_surface(&self, surface: &WlSurface) -> Option<Output> {
        self.space.outputs().find(|output| layer_map_for_output(output).layer_for_surface(surface, WindowSurfaceType::TOPLEVEL).is_some()).cloned()
    }

    pub(in crate::core) fn refresh_fractional_scales(&self) {
        let toplevels = self.windows().filter_map(ShellWindow::root_surface);
        let layers = self.space.outputs().flat_map(|output| layer_map_for_output(output).layers().map(|layer| layer.wl_surface().clone()).collect::<Vec<_>>());
        for root in toplevels.chain(layers) {
            let scale = self.preferred_scale_for(&root);
            with_surface_tree_downward(
                &root,
                (),
                |_, _, ()| TraversalAction::DoChildren(()),
                |_, states, ()| {
                    with_fractional_scale(states, |state| state.set_preferred_scale(scale));
                },
                |_, _, ()| true,
            );
        }
    }
}
