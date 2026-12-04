use smithay::{
    backend::{
        allocator::dmabuf::Dmabuf,
        renderer::{ImportDma, ImportEgl},
    },
    reexports::wayland_server::DisplayHandle,
    wayland::dmabuf::DmabufState,
};
use tracing::{info, warn};

use super::HazelTtyBackend;
use crate::core::handlers::dmabuf::create_dmabuf_global;

impl HazelTtyBackend {
    pub(super) fn share_primary_gpu_with_clients(&mut self, display_handle: &DisplayHandle, dmabuf_state: &mut DmabufState) {
        let Ok(mut renderer) = self.gpu_manager.single_renderer(&self.primary_gpu) else {
            warn!("No renderer available for primary GPU after device init");
            return;
        };
        if let Err(e) = renderer.bind_wl_display(display_handle) {
            warn!("Failed to bind renderer to display: {e}");
        }
        create_dmabuf_global(display_handle, dmabuf_state, Some(self.primary_gpu), &renderer.dmabuf_formats());
        info!("Initialized renderer");
    }

    pub fn import_on_primary_gpu(&mut self, dmabuf: &Dmabuf) -> bool {
        let imported = self.gpu_manager.single_renderer(&self.primary_gpu).is_ok_and(|mut renderer| renderer.import_dmabuf(dmabuf, None).is_ok());
        if imported && dmabuf.node().is_none() {
            dmabuf.set_node(self.primary_gpu);
        }
        imported
    }
}
