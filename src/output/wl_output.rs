use smithay::wayland::output::OutputHandler;
use tracing::info;

use crate::compositor::Hazel;

impl OutputHandler for Hazel {
    fn output_bound(&mut self, output: smithay::output::Output, wl_output: smithay::reexports::wayland_server::protocol::wl_output::WlOutput) {
        info!("Output bound: {}", output.name());
        self.compositor.protocols.foreign_toplevels.output_bound(&output, &wl_output);
    }
}
