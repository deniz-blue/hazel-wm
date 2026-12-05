use smithay::wayland::xdg_foreign::{XdgForeignHandler, XdgForeignState};

use crate::compositor::Hazel;

impl XdgForeignHandler for Hazel {
    fn xdg_foreign_state(&mut self) -> &mut XdgForeignState {
        &mut self.compositor.protocols.xdg_foreign_state
    }
}
