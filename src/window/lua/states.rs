use mlua::UserData;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;

use crate::{
    lua::{
        collections::name_set::{add_set_fields, add_set_methods},
        named_values::{name_of, names, value_named},
        typedefs::typed_registration::TypedMethods,
        userdata::unknown_fields::add_unknown_field_errors,
    },
    window::{lua::Window, shell_window::ShellWindow},
};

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
    value_named(&WINDOW_STATES, name)
}

fn state_name(state: xdg_toplevel::State) -> &'static str {
    name_of(&WINDOW_STATES, state).unwrap_or("unknown")
}

impl WindowStates {
    fn set(&self, name: &str, enabled: bool) {
        if let Some(state) = state_from_name(name)
            && let Some(window) = self.0.upgrade()
        {
            window.set_shell_state(state, enabled);
        }
    }

    fn has(&self, name: &str) -> bool {
        state_from_name(name).is_some_and(|state| self.0.upgrade().is_some_and(|window| window.has_shell_state(state)))
    }

    fn list(&self) -> Vec<String> {
        self.0.upgrade().into_iter().flat_map(|window| window.shell_states()).map(|state| state_name(state).to_string()).collect()
    }
}

impl UserData for WindowStates {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        add_set_fields(fields, names(&WINDOW_STATES), Self::has);
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "WindowStates");
        add_set_methods(methods, "WindowState", Self::list);
        methods.add_typed_method("set(name: WindowState, enabled: boolean)", |_, this, (name, enabled): (String, bool)| {
            this.set(&name, enabled);
            Ok(())
        });
    }
}
