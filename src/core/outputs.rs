use smithay::{
    desktop::layer_map_for_output,
    output::{Mode, Output, PhysicalProperties, Scale, Subpixel},
    reexports::wayland_server::backend::GlobalId,
    utils::{Logical, Point, Size, Transform},
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    wayland::{
        compositor::{TraversalAction, with_surface_tree_downward},
        fractional_scale::with_fractional_scale,
    },
};
use std::cell::{Cell, RefCell};

use tracing::info;

use crate::{
    backend::{Backend, ModeChange},
    core::{Hazel, compositor::HazelCompositor},
    lua::api::wm_outputs::Output as LuaOutput,
};

const MAXIMUM_VIRTUAL_OUTPUT_SIZE: i32 = 16384;

#[derive(Default)]
struct OutputGlobal(RefCell<Option<GlobalId>>);
struct VirtualOutput;

struct OutputSwitches {
    ignored: Cell<bool>,
    powered: Cell<bool>,
}

impl Default for OutputSwitches {
    fn default() -> Self {
        Self { ignored: Cell::new(false), powered: Cell::new(true) }
    }
}

fn output_switches(output: &Output) -> &OutputSwitches {
    output.user_data().insert_if_missing(OutputSwitches::default);
    output.user_data().get::<OutputSwitches>().expect("inserted above")
}

fn output_global(output: &Output) -> &OutputGlobal {
    output.user_data().insert_if_missing(OutputGlobal::default);
    output.user_data().get::<OutputGlobal>().expect("inserted above")
}

pub fn is_output_ignored(output: &Output) -> bool {
    output_switches(output).ignored.get()
}

pub fn is_output_powered(output: &Output) -> bool {
    output_switches(output).powered.get()
}

pub fn is_output_drawn(output: &Output) -> bool {
    !is_output_ignored(output) && is_output_powered(output)
}

pub fn check_output_scale(scale: f64) -> Result<(), String> {
    if scale.is_finite() && (0.25..=8.0).contains(&scale) { Ok(()) } else { Err(format!("scale must be between 0.25 and 8, got {scale}")) }
}

pub fn is_virtual_output(output: &Output) -> bool {
    output.user_data().get::<VirtualOutput>().is_some()
}

pub fn mark_virtual_output(output: &Output) {
    output.user_data().insert_if_missing(|| VirtualOutput);
}

impl HazelCompositor {
    pub fn position_after_last_output(&self) -> Point<i32, Logical> {
        let right_edge = self
            .space
            .outputs()
            .filter_map(|output| self.space.output_geometry(output))
            .map(|geometry| geometry.loc.x.saturating_add(geometry.size.w))
            .max()
            .unwrap_or(0);
        Point::from((right_edge, 0))
    }

    pub fn outputs_with_ignored_last(&self) -> Vec<Output> {
        let mut outputs = self.all_outputs.clone();
        outputs.sort_by_key(is_output_ignored);
        outputs
    }

    pub fn is_window_only_on_undrawn_outputs(&self, window: &smithay::desktop::Window) -> bool {
        let outputs = self.space.outputs_for_element(window);
        !outputs.is_empty() && outputs.iter().all(|output| !is_output_drawn(output))
    }

    pub fn virtual_outputs(&self) -> Vec<Output> {
        self.space.outputs().filter(|output| is_virtual_output(output)).cloned().collect()
    }
}

impl Hazel {
    pub fn register_output(&mut self, output: &Output, position: Option<Point<i32, Logical>>) {
        info!("Output added: {}", output.name());
        if !self.compositor.all_outputs.contains(output) {
            self.compositor.all_outputs.push(output.clone());
        }
        self.put_output_in_layout(output, position);
    }

    fn put_output_in_layout(&mut self, output: &Output, position: Option<Point<i32, Logical>>) {
        let global = output.create_global::<Hazel>(&self.display_handle);
        *output_global(output).0.borrow_mut() = Some(global);
        let position = position.unwrap_or_else(|| self.compositor.position_after_last_output());
        output.change_current_state(None, None, None, Some(position));
        self.compositor.space.map_output(output, position);
        layer_map_for_output(output).arrange();
        self.compositor.refresh_fractional_scales();
    }

    pub fn unregister_output(&mut self, output: &Output) {
        info!("Output removed: {}", output.name());
        if !is_output_ignored(output) {
            let _ = self.wm().outputs.events.emit("removed", LuaOutput::new(output));
            self.take_output_out_of_layout(output);
        }
        self.compositor.all_outputs.retain(|known| known != output);
    }

    fn take_output_out_of_layout(&mut self, output: &Output) {
        for request in self.take_capture_requests(output) {
            self.fail_capture(request);
        }
        let layers: Vec<_> = layer_map_for_output(output).layers().cloned().collect();
        for layer in layers {
            layer.layer_surface().send_close();
            layer_map_for_output(output).unmap_layer(&layer);
            self.close_layer_in_lua(&layer);
        }
        self.compositor.drawing.forget_output(output);
        self.compositor.space.unmap_output(output);
        if let Some(global) = output_global(output).0.borrow_mut().take() {
            self.display_handle.remove_global::<Hazel>(global);
        }
        self.compositor.refresh_fractional_scales();
    }

    pub fn set_output_ignored(&mut self, output: &Output, ignored: bool) {
        if is_output_ignored(output) == ignored || !self.compositor.all_outputs.contains(output) {
            return;
        }
        if ignored {
            info!("Output ignored: {}", output.name());
            let _ = self.wm().outputs.events.emit("removed", LuaOutput::new(output));
            self.take_output_out_of_layout(output);
            output_switches(output).ignored.set(true);
        } else {
            info!("Output no longer ignored: {}", output.name());
            output_switches(output).ignored.set(false);
            self.put_output_in_layout(output, Some(output.current_location()));
            let _ = self.wm().outputs.events.emit("added", LuaOutput::new(output));
        }
        self.backend.show_output(output, is_output_drawn(output), &self.compositor.loop_handle);
    }

    pub fn set_output_powered(&mut self, output: &Output, powered: bool) {
        if is_output_powered(output) == powered {
            return;
        }
        info!("Output {} powered {}", output.name(), if powered { "on" } else { "off" });
        output_switches(output).powered.set(powered);
        if is_output_ignored(output) {
            return;
        }
        self.backend.show_output(output, powered, &self.compositor.loop_handle);
        let _ = self.wm().outputs.events.emit("changed", LuaOutput::new(output));
    }

    pub fn add_virtual_output(&mut self, name: &str, size: Size<i32, Logical>) -> mlua::Result<Output> {
        if !matches!(self.backend, Backend::Winit(_)) {
            return Err(mlua::Error::external("virtual outputs exist only on the nested backend"));
        }
        if !(1..=MAXIMUM_VIRTUAL_OUTPUT_SIZE).contains(&size.w) || !(1..=MAXIMUM_VIRTUAL_OUTPUT_SIZE).contains(&size.h) {
            return Err(mlua::Error::external(format!("a virtual output is between 1x1 and {0}x{0}, got {1}x{2}", MAXIMUM_VIRTUAL_OUTPUT_SIZE, size.w, size.h)));
        }
        if self.compositor.space.outputs().any(|output| output.name() == name) {
            return Err(mlua::Error::external(format!("there is already an output named {name:?}")));
        }
        let output = Output::new(
            name.to_owned(),
            PhysicalProperties { size: (0, 0).into(), subpixel: Subpixel::Unknown, make: "Hazel".into(), model: "Virtual".into(), serial_number: String::new() },
        );
        let mode = Mode { size: (size.w, size.h).into(), refresh: 60_000 };
        output.change_current_state(Some(mode), Some(Transform::Normal), None, None);
        output.set_preferred(mode);
        mark_virtual_output(&output);
        self.add_output(&output);
        Ok(output)
    }

    pub fn add_output(&mut self, output: &Output) {
        self.register_output(output, None);
        let _ = self.wm().outputs.events.emit("added", LuaOutput::new(output));
    }

    pub fn remove_virtual_output(&mut self, output: &Output) -> Result<(), String> {
        if !is_virtual_output(output) {
            return Err(format!("{} is not a virtual output", output.name()));
        }
        self.unregister_output(output);
        Ok(())
    }

    pub fn set_output_scale(&mut self, output: &Output, scale: f64) {
        output.change_current_state(None, None, Some(Scale::Fractional(scale)), None);
        self.output_geometry_changed(output);
    }

    pub fn set_output_position(&mut self, output: &Output, position: Point<i32, Logical>) {
        output.change_current_state(None, None, None, Some(position));
        if !is_output_ignored(output) {
            self.compositor.space.map_output(output, position);
        }
        self.output_geometry_changed(output);
    }

    pub fn set_output_transform(&mut self, output: &Output, transform: Transform) {
        output.change_current_state(None, Some(transform), None, None);
        self.output_geometry_changed(output);
    }

    pub fn set_output_mode(&mut self, output: &Output, mode: Mode) -> Result<(), String> {
        match self.backend.request_output_mode(output, mode)? {
            ModeChange::Applied => self.output_geometry_changed(output),
            ModeChange::Requested => {}
        }
        Ok(())
    }

    pub fn output_geometry_changed(&mut self, output: &Output) {
        if is_output_ignored(output) {
            return;
        }
        layer_map_for_output(output).arrange();
        self.compositor.refresh_fractional_scales();
        let _ = self
            .wm()
            .outputs
            .events
            .emit("changed", LuaOutput::new(output));
        self.emit_layers_changed(output);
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
        self.space
            .outputs()
            .find(|output| {
                layer_map_for_output(output)
                    .layer_for_surface(surface, smithay::desktop::WindowSurfaceType::TOPLEVEL)
                    .is_some()
            })
            .cloned()
    }

    pub fn refresh_fractional_scales(&self) {
        let toplevels = self
            .windows()
            .filter_map(super::shell_window::ShellWindow::root_surface);
        let layers = self.space.outputs().flat_map(|output| {
            layer_map_for_output(output)
                .layers()
                .map(|layer| layer.wl_surface().clone())
                .collect::<Vec<_>>()
        });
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

#[cfg(test)]
mod tests {
    use super::*;

    fn output(name: &str) -> Output {
        Output::new(name.to_owned(), PhysicalProperties { size: (0, 0).into(), subpixel: Subpixel::Unknown, make: String::new(), model: String::new(), serial_number: String::new() })
    }

    #[test]
    fn a_new_output_is_in_the_layout_powered_and_drawn() {
        let output = output("DP-1");
        assert!(!is_output_ignored(&output));
        assert!(is_output_powered(&output));
        assert!(is_output_drawn(&output));
    }

    #[test]
    fn an_output_is_drawn_only_while_powered_and_not_ignored() {
        let output = output("DP-1");
        output_switches(&output).powered.set(false);
        assert!(!is_output_drawn(&output));
        output_switches(&output).powered.set(true);
        output_switches(&output).ignored.set(true);
        assert!(!is_output_drawn(&output));
    }

    #[test]
    fn scales_from_a_quarter_to_eight_are_allowed() {
        assert!(check_output_scale(0.25).is_ok());
        assert!(check_output_scale(8.0).is_ok());
        assert!(check_output_scale(0.2).is_err());
        assert!(check_output_scale(f64::NAN).is_err());
    }
}
