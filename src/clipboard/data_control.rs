use smithay::wayland::selection::{
    ext_data_control::{DataControlHandler as ExtDataControlHandler, DataControlState as ExtDataControlState},
    wlr_data_control::{DataControlHandler as WlrDataControlHandler, DataControlState as WlrDataControlState},
};

use crate::compositor::Hazel;

impl WlrDataControlHandler for Hazel {
    fn data_control_state(&mut self) -> &mut WlrDataControlState {
        &mut self.compositor.protocols.wlr_data_control_state
    }
}

impl ExtDataControlHandler for Hazel {
    fn data_control_state(&mut self) -> &mut ExtDataControlState {
        &mut self.compositor.protocols.ext_data_control_state
    }
}
