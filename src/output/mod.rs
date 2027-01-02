pub mod area;
mod area_lookups;
pub mod edid;
pub mod gamma;
pub mod lua;
#[cfg(test)]
mod lua_tests;
pub mod management;
pub mod power;
pub mod unplugging;
pub mod view;
mod virtual_frames;
mod wl_output;

use std::{
    cell::{Cell, RefCell},
    time::Duration,
};

use smithay::{
    desktop::layer_map_for_output,
    output::{Mode, Output, PhysicalProperties, Scale, Subpixel},
    reexports::wayland_server::backend::GlobalId,
    utils::{Logical, Point, Size, Transform},
};
use tracing::info;

use crate::{
    backend::{Backend, ModeChange},
    compositor::{Hazel, state::HazelCompositor},
    lua::object_data::DataOwner,
    output::{lua::Output as LuaOutput, unplugging::is_output_unplugged},
};

const MAXIMUM_VIRTUAL_OUTPUT_SIZE: i32 = 16384;

#[derive(Default)]
struct OutputGlobal(RefCell<Option<GlobalId>>);
struct VirtualOutput;

struct OutputSwitches {
    ignored: Cell<bool>,
    powered: Cell<bool>,
    removal_being_announced: Cell<bool>,
}

impl Default for OutputSwitches {
    fn default() -> Self {
        Self { ignored: Cell::new(false), powered: Cell::new(true), removal_being_announced: Cell::new(false) }
    }
}

fn output_switches(output: &Output) -> &OutputSwitches {
    output.user_data().get_or_insert(OutputSwitches::default)
}

fn output_global(output: &Output) -> &OutputGlobal {
    output.user_data().get_or_insert(OutputGlobal::default)
}

pub fn is_output_ignored(output: &Output) -> bool {
    output_switches(output).ignored.get()
}

pub fn is_output_powered(output: &Output) -> bool {
    output_switches(output).powered.get()
}

pub fn is_output_drawn(output: &Output) -> bool {
    !is_output_ignored(output) && is_output_powered(output) && !is_output_unplugged(output)
}

pub fn refresh_interval(output: &Output) -> Duration {
    // wl_output and smithay give the refresh rate in mHz.
    let millihertz = output.current_mode().and_then(|mode| u64::try_from(mode.refresh).ok()).filter(|refresh| *refresh > 0).unwrap_or(60_000);
    Duration::from_nanos(1_000_000_000_000 / millihertz)
}

pub fn check_output_scale(scale: f64) -> Result<(), String> {
    if scale.is_finite() && (0.25..=8.0).contains(&scale) { Ok(()) } else { Err(format!("scale must be between 0.25 and 8, got {scale}")) }
}

pub fn is_virtual_output(output: &Output) -> bool {
    output.user_data().get::<VirtualOutput>().is_some()
}

pub fn check_virtual_output_mode(output: &Output, wanted: Mode) -> Result<(), String> {
    let kept = output.current_mode().is_some_and(|own| own.size == wanted.size && (wanted.refresh == 0 || own.refresh == wanted.refresh));
    if kept { Ok(()) } else { Err(format!("{} is virtual and keeps the mode it was added with", output.name())) }
}

fn mark_virtual_output(output: &Output) {
    output.user_data().insert_if_missing(|| VirtualOutput);
}

impl HazelCompositor {
    fn position_after_last_output(&self) -> Point<i32, Logical> {
        let right_edge = self
            .space
            .outputs()
            .filter_map(|output| self.space.output_geometry(output))
            .map(|geometry| geometry.loc.x.saturating_add(geometry.size.w))
            .max()
            .unwrap_or_default();
        Point::from((right_edge, 0))
    }

    pub fn outputs_with_ignored_last(&self) -> Vec<Output> {
        let mut outputs = self.all_outputs.clone();
        outputs.sort_by_key(is_output_ignored);
        outputs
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
        let global = output.create_global::<Self>(&self.display_handle);
        *output_global(output).0.borrow_mut() = Some(global);
        let position = position.unwrap_or_else(|| self.compositor.position_after_last_output());
        output.change_current_state(None, None, None, Some(position));
        self.compositor.space.map_output(output, position);
        layer_map_for_output(output).arrange();
        self.compositor.refresh_fractional_scales();
    }

    pub fn unregister_output(&mut self, output: &Output) {
        info!("Output removed: {}", output.name());
        self.mark_removal_underway(output);
        if !is_output_ignored(output) {
            self.announce_output_removed(output);
            self.take_output_out_of_layout(output);
        }
        self.compositor.all_outputs.retain(|known| known != output);
        self.drop_object_data(&DataOwner::Output(output.downgrade()));
    }

    fn announce_output_removed(&mut self, output: &Output) {
        if output_switches(output).removal_being_announced.replace(true) {
            return;
        }
        let _ = self.wm().outputs.events.emit("removed", LuaOutput::new(output));
        output_switches(output).removal_being_announced.set(false);
    }

    fn take_output_out_of_layout(&mut self, output: &Output) {
        let layers: Vec<_> = layer_map_for_output(output).layers().cloned().collect();
        for layer in layers {
            layer.layer_surface().send_close();
            layer_map_for_output(output).unmap_layer(&layer);
            self.close_layer_in_lua(&layer);
        }
        self.compositor.drawing.forget_output(output);
        self.end_gamma_controls_on(output);
        self.compositor.space.unmap_output(output);
        if let Some(global) = output_global(output).0.borrow_mut().take() {
            self.display_handle.remove_global::<Self>(global);
        }
        self.compositor.refresh_fractional_scales();
        self.confirm_lock_when_covered();
    }

    pub fn set_output_ignored(&mut self, output: &Output, ignored: bool) {
        let is_already_leaving = output_switches(output).removal_being_announced.get();
        if is_output_ignored(output) == ignored || is_already_leaving || !self.compositor.all_outputs.contains(output) {
            return;
        }
        if ignored {
            info!("Output ignored: {}", output.name());
            self.announce_output_removed(output);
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
        if !(1..=MAXIMUM_VIRTUAL_OUTPUT_SIZE).contains(&size.w) || !(1..=MAXIMUM_VIRTUAL_OUTPUT_SIZE).contains(&size.h) {
            return Err(mlua::Error::external(format!(
                "a virtual output is between 1x1 and {0}x{0}, got {1}x{2}",
                MAXIMUM_VIRTUAL_OUTPUT_SIZE, size.w, size.h
            )));
        }
        if self.compositor.space.outputs().any(|output| output.name() == name) {
            return Err(mlua::Error::external(format!("there is already an output named {name:?}")));
        }
        let output = Output::new(
            name.to_owned(),
            PhysicalProperties {
                size: (0, 0).into(),
                subpixel: Subpixel::Unknown,
                make: "Hazel".into(),
                model: "Virtual".into(),
                serial_number: String::new(),
            },
        );
        let mode = Mode { size: (size.w, size.h).into(), refresh: 60_000 };
        output.change_current_state(Some(mode), Some(Transform::Normal), None, None);
        output.set_preferred(mode);
        mark_virtual_output(&output);
        self.add_output(&output);
        if matches!(self.backend, Backend::Udev(_)) {
            self.start_virtual_output_frames(&output);
        }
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
        area::reset_area_size_if_screen_changed(output);
        if is_output_ignored(output) {
            return;
        }
        layer_map_for_output(output).arrange();
        self.compositor.refresh_fractional_scales();
        if let Some(geometry) = self.compositor.space.output_geometry(output) {
            self.compositor.session_lock.resize_surfaces_on(output, geometry.size);
        }
        let _ = self.wm().outputs.events.emit("changed", LuaOutput::new(output));
        self.emit_layers_changed(output);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(name: &str) -> Output {
        Output::new(
            name.to_owned(),
            PhysicalProperties { size: (0, 0).into(), subpixel: Subpixel::Unknown, make: String::new(), model: String::new(), serial_number: String::new() },
        )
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
    fn a_refresh_rate_in_millihertz_gives_the_time_between_frames() {
        let output = output("DP-1");
        output.change_current_state(Some(Mode { size: (800, 600).into(), refresh: 144_000 }), None, None, None);
        assert_eq!(refresh_interval(&output), Duration::from_nanos(6_944_444));
    }

    #[test]
    fn scales_from_a_quarter_to_eight_are_allowed() {
        assert!(check_output_scale(0.25).is_ok());
        assert!(check_output_scale(8.0).is_ok());
        assert!(check_output_scale(0.2).is_err());
        assert!(check_output_scale(f64::NAN).is_err());
    }
}
