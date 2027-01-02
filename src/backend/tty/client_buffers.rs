use smithay::{
    backend::{
        allocator::dmabuf::Dmabuf,
        drm::DrmDeviceFd,
        renderer::{ImportDma, ImportEgl},
    },
    output::Output,
    reexports::wayland_server::DisplayHandle,
    wayland::dmabuf::DmabufState,
};
use tracing::{info, warn};

use super::HazelTtyBackend;
use crate::{capture::target::DmabufCaptureSupport, output::is_virtual_output, surface::dmabuf::create_dmabuf_global};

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
        self.primary_gpu_capture = DmabufCaptureSupport::for_renderer(self.primary_gpu, &renderer);
        info!("Initialized renderer");
    }

    pub fn primary_gpu_device(&self) -> Option<DrmDeviceFd> {
        self.output_devices.values().find(|device| device.render_node == self.primary_gpu).map(|device| device.drm.device_fd().clone())
    }

    pub fn dmabuf_capture_support(&self, output: &Output) -> Option<&DmabufCaptureSupport> {
        let drawn_on_primary_gpu = self
            .output_devices
            .values()
            .any(|device| device.render_node == self.primary_gpu && device.surfaces.values().any(|surface| surface.output == *output));
        self.primary_gpu_capture.as_ref().filter(|_| drawn_on_primary_gpu || is_virtual_output(output))
    }

    pub fn import_on_primary_gpu(&mut self, dmabuf: &Dmabuf) -> bool {
        let imported = self.gpu_manager.single_renderer(&self.primary_gpu).is_ok_and(|mut renderer| renderer.import_dmabuf(dmabuf, None).is_ok());
        if imported && dmabuf.node().is_none() {
            dmabuf.set_node(self.primary_gpu);
        }
        imported
    }
}
