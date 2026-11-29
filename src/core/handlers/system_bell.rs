use smithay::{
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    wayland::xdg_system_bell::XdgSystemBellHandler,
};

use crate::{core::Hazel, lua::api::wm_windows::Window as LuaWindow};

impl XdgSystemBellHandler for Hazel {
    fn ring(&mut self, surface: Option<WlSurface>) {
        let Some(window) = surface.and_then(|surface| self.compositor.window_of_surface(&surface)) else {
            return;
        };
        self.emit_window_event(&window, "bell", LuaWindow(window.clone()));
    }
}

