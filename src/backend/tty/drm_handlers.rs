use smithay::{
    backend::drm::{DrmEventMetadata, DrmNode},
    reexports::drm::control::crtc::Handle as CrtcHandle,
};

use super::HazelTtyBackend;

impl HazelTtyBackend {
    pub fn on_vblank(&mut self, node: DrmNode, crtc: CrtcHandle, _meta: DrmEventMetadata) -> Option<u64> {
        let surface = self.output_devices.get_mut(&node)?.surfaces.get_mut(&crtc)?;
        let _ = surface.compositor.frame_submitted();
        surface.frame_queued_by_generation.take().filter(|generation| *generation == surface.render_generation)
    }
}
