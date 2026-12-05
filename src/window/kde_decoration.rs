use smithay::wayland::shell::kde::decoration::{KdeDecorationHandler, KdeDecorationState};

use crate::compositor::Hazel;

impl KdeDecorationHandler for Hazel {
    fn kde_decoration_state(&self) -> &KdeDecorationState {
        &self.compositor.protocols.kde_decoration_state
    }
}
