use crate::lua::api::unknown_fields::add_unknown_field_errors;
use mlua::UserData;
use smithay::{
    desktop::Window,
    reexports::wayland_protocols::xdg::shell::server::xdg_toplevel,
};

use crate::{core::shell_window::ShellWindow, lua::typedefs::typed_registration::TypedMethods};

pub struct WindowStates(pub Window);


pub const WINDOW_STATES: [(&str, xdg_toplevel::State); 9] = [
    ("maximized", xdg_toplevel::State::Maximized),
    ("fullscreen", xdg_toplevel::State::Fullscreen),
    ("resizing", xdg_toplevel::State::Resizing),
    ("activated", xdg_toplevel::State::Activated),
    ("tiled_left", xdg_toplevel::State::TiledLeft),
    ("tiled_right", xdg_toplevel::State::TiledRight),
    ("tiled_top", xdg_toplevel::State::TiledTop),
    ("tiled_bottom", xdg_toplevel::State::TiledBottom),
    ("suspended", xdg_toplevel::State::Suspended),
];

fn state_from_name(name: &str) -> Option<xdg_toplevel::State> {
    WINDOW_STATES.iter().find(|(candidate, _)| *candidate == name).map(|(_, state)| *state)
}

fn state_name(state: &xdg_toplevel::State) -> &'static str {
    WINDOW_STATES.iter().find(|(_, candidate)| candidate == state).map_or("unknown", |(name, _)| name)
}

impl WindowStates {
    pub fn set(&self, name: &str, enabled: bool) {
        if let Some(state) = state_from_name(name) {
            self.0.set_shell_state(state, enabled);
        }
    }

    pub fn has(&self, name: &str) -> bool {
        state_from_name(name).is_some_and(|state| self.0.has_shell_state(state))
    }

    pub fn list(&self) -> Vec<String> {
        self.0
            .shell_states()
            .iter()
            .map(|state| state_name(state).to_string())
            .collect()
    }
}

impl UserData for WindowStates {
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "WindowStates");
        methods.add_typed_method("set(name: WindowState, enabled: boolean)", |_, this, (name, enabled): (String, bool)| {
            this.set(&name, enabled);
            Ok(())
        });
        methods.add_typed_method("has(name: WindowState): boolean", |_, this, name: String| Ok(this.has(&name)));
        methods.add_typed_method("list(): WindowState[]", |_, this, _: ()| Ok(this.list()));
    }
}
