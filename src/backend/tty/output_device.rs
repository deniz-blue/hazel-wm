use std::collections::HashMap;

use smithay::{
    backend::{
        allocator::gbm::{GbmAllocator, GbmDevice},
        drm::{DrmDevice, DrmDeviceFd, DrmNode, compositor::DrmCompositor, exporter::gbm::GbmFramebufferExporter},
    },
    desktop::utils::OutputPresentationFeedback,
    output::Output,
    reexports::{
        calloop::RegistrationToken,
        drm::control::{Mode as DrmMode, connector, crtc},
    },
};
use smithay_drm_extras::drm_scanner::DrmScanner;

use super::{frame_schedule::FrameSchedule, gamma::CrtcGamma, probing::ProbeStage};

type HazelDrmCompositor = DrmCompositor<GbmAllocator<DrmDeviceFd>, GbmFramebufferExporter<DrmDeviceFd>, OutputPresentationFeedback, DrmDeviceFd>;

#[derive(Debug)]
pub struct Surface {
    pub compositor: HazelDrmCompositor,
    pub connector: connector::Handle,
    pub output: Output,
    pub gamma: CrtcGamma,
    pub drm_modes: Vec<DrmMode>,
    pub frames: FrameSchedule,
}

#[derive(Debug)]
pub struct OutputDevice {
    pub token: RegistrationToken,
    pub render_node: DrmNode,
    pub drm: DrmDevice,
    pub gbm: GbmDevice<DrmDeviceFd>,
    pub allocator: GbmAllocator<DrmDeviceFd>,
    pub drm_scanner: DrmScanner,
    pub probe_stage: ProbeStage,
    pub surfaces: HashMap<crtc::Handle, Surface>,
}
