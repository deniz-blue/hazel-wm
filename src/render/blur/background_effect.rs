use smithay::{
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    wayland::{
        background_effect::{BackgroundEffectSurfaceCachedState, ExtBackgroundEffectHandler},
        compositor::{RegionAttributes, with_states},
    },
};

use crate::{
    compositor::Hazel,
    window::lua::{Window as LuaWindow, requests::WindowBlurRequest},
};

impl ExtBackgroundEffectHandler for Hazel {
    fn set_blur_region(&mut self, surface: WlSurface, _region: RegionAttributes) {
        let Some(window) = self.compositor.window_of_surface(&surface) else {
            return;
        };
        let request = WindowBlurRequest::new(LuaWindow(window.clone()));
        self.emit_window_event(&window, "blur_request", request.clone());
        if request.default_action.is_prevented() {
            with_states(&surface, |states| states.cached_state.get::<BackgroundEffectSurfaceCachedState>().pending().blur_region = None);
        }
    }
}
