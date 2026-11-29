use smithay::desktop::Window;

use crate::core::{compositor::HazelCompositor, window_properties::window_properties};

pub fn window_z(window: &Window) -> i32 {
    window_properties(window).borrow().z
}

impl HazelCompositor {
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
