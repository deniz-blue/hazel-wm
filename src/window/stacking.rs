use smithay::{desktop::Window, reexports::wayland_protocols::xdg::shell::server::xdg_toplevel};

use crate::{compositor::state::HazelCompositor, window::properties::window_properties};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RelativeToTopLayer {
    Above,
    Below,
}

fn window_z(window: &Window) -> i32 {
    window_properties(window).borrow().z
}

impl HazelCompositor {
    pub fn relative_to_top_layer(&self, window: &Window) -> RelativeToTopLayer {
        if self.window_has_state(window, xdg_toplevel::State::Fullscreen) { RelativeToTopLayer::Above } else { RelativeToTopLayer::Below }
    }

    pub fn windows_front_first(&self, side: RelativeToTopLayer) -> impl Iterator<Item = &Window> {
        self.space.elements().rev().filter(move |window| self.relative_to_top_layer(window) == side)
    }

    pub fn restack(&mut self) {
        let mut order: Vec<Window> = self.space.elements().cloned().collect();
        if order.windows(2).all(|pair| window_z(&pair[0]) <= window_z(&pair[1])) {
            return;
        }
        order.sort_by_key(window_z);
        for window in &order {
            self.space.raise_element(window, false);
        }
    }

    pub fn set_window_z(&mut self, window: &Window, z: i32) {
        window_properties(window).borrow_mut().z = z;
        self.restack();
    }
}
