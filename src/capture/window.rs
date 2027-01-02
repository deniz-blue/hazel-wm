use smithay::{
    backend::renderer::{
        Color32F, RendererSuper,
        element::{Kind, surface::render_elements_from_surface_tree},
    },
    desktop::Window,
    utils::{Physical, Point, Scale, Size},
    wayland::seat::WaylandFocus,
};

use crate::{
    capture::CaptureRequest,
    compositor::state::HazelCompositor,
    render::elements::{HazelElement, HazelRenderer},
    window::{rendering::popup_elements, shell_window::ShellWindow},
};

impl HazelCompositor {
    pub fn window_capture_scale(&self, window: &Window) -> f64 {
        window.wl_surface().map_or(1.0, |surface| self.preferred_scale_for(&surface))
    }

    pub fn window_capture_size(&self, window: &Window) -> Option<Size<i32, Physical>> {
        if !window.is_shell_alive() || !self.windows().any(|open| open == window) {
            return None;
        }
        let size: Size<i32, Physical> = window.geometry().size.to_f64().to_physical(self.window_capture_scale(window)).to_i32_round();
        (size.w > 0 && size.h > 0).then_some(size)
    }

    pub fn window_capture_elements<R>(&self, renderer: &mut R, window: &Window, with_cursor: bool) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        if self.session_lock.is_active() {
            return vec![];
        }
        let Some(surface) = window.wl_surface() else {
            return vec![];
        };
        let scale = Scale::from(self.window_capture_scale(window));
        let origin = Point::default() - window.geometry().loc.to_physical_precise_round(scale);
        let cursor = if with_cursor { self.cursor_elements_over_window(renderer, window, scale) } else { vec![] };
        let popups = popup_elements(renderer, window, &surface, origin, scale, 1.0);
        let content = render_elements_from_surface_tree(renderer, &surface, origin, scale, 1.0, Kind::Unspecified);
        cursor.into_iter().chain(popups.into_iter().chain(content).map(HazelElement::Space)).collect()
    }

    pub fn window_capture_background(&self) -> Color32F {
        if self.session_lock.is_active() { self.backdrop_color().into() } else { Color32F::TRANSPARENT }
    }

    pub fn windows_being_captured(&self) -> Vec<Window> {
        let mut windows: Vec<Window> = vec![];
        for window in self.protocols.image_capture.windows_of_sessions() {
            if !windows.contains(&window) {
                windows.push(window);
            }
        }
        windows
    }

    pub fn take_window_capture_requests(&mut self) -> Vec<(Window, CaptureRequest)> {
        let frames = self.protocols.image_capture.take_window_frames();
        let (ready, waiting): (Vec<_>, Vec<_>) = frames.into_iter().partition(|(window, frame)| self.window_capture_size(window) == Some(frame.size()));
        self.protocols.image_capture.put_back(waiting.into_iter().map(|(_, frame)| frame));
        ready.into_iter().map(|(window, frame)| (window, CaptureRequest::from(frame))).collect()
    }
}
