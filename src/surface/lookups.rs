use smithay::{
    desktop::{LayerSurface, Window, WindowSurface, WindowSurfaceType, find_popup_root_surface, layer_map_for_output},
    reexports::wayland_server::{Client, Resource, protocol::wl_surface::WlSurface},
    wayland::{compositor::get_parent, shell::xdg::ToplevelSurface},
};

use crate::compositor::{Hazel, state::HazelCompositor};

fn subsurface_root(surface: &WlSurface) -> WlSurface {
    let mut root = surface.clone();
    while let Some(parent) = get_parent(&root) {
        root = parent;
    }
    root
}

impl HazelCompositor {
    pub fn shell_root_of(&self, surface: &WlSurface) -> WlSurface {
        let root = subsurface_root(surface);
        self.protocols.popups.find_popup(&root).and_then(|popup| find_popup_root_surface(&popup).ok()).unwrap_or(root)
    }

    pub fn window_of_surface(&self, surface: &WlSurface) -> Option<Window> {
        let root = self.shell_root_of(surface);
        self.window_with_root_surface(&root).cloned()
    }

    pub fn parent_of_window(&self, window: &Window) -> Option<Window> {
        let WindowSurface::Wayland(toplevel) = window.underlying_surface();
        self.window_of_surface(&toplevel.parent()?)
    }

    pub fn layer_of_surface(&self, surface: &WlSurface) -> Option<LayerSurface> {
        let root = self.shell_root_of(surface);
        self.space.outputs().find_map(|output| layer_map_for_output(output).layer_for_surface(&root, WindowSurfaceType::TOPLEVEL).cloned())
    }

    pub fn all_layers(&self) -> Vec<LayerSurface> {
        self.space.outputs().flat_map(|output| layer_map_for_output(output).layers().cloned().collect::<Vec<_>>()).collect()
    }
}

impl Hazel {
    pub fn window_for_toplevel(&self, toplevel: &ToplevelSurface) -> Option<Window> {
        self.compositor.window_of_surface(toplevel.wl_surface())
    }

    pub fn client_of(&self, surface: &WlSurface) -> Option<Client> {
        self.display_handle.get_client(surface.id()).ok()
    }
}
