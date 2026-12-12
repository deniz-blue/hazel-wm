use std::{collections::HashMap, time::Instant};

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

use super::gamma::CrtcGamma;

type HazelDrmCompositor = DrmCompositor<GbmAllocator<DrmDeviceFd>, GbmFramebufferExporter<DrmDeviceFd>, OutputPresentationFeedback, DrmDeviceFd>;

#[derive(Debug)]
pub struct Surface {
    pub compositor: HazelDrmCompositor,
    pub connector: connector::Handle,
    pub output: Output,
    pub gamma: CrtcGamma,
    pub drm_modes: Vec<DrmMode>,
    pub render_generation: u64,
    pub queued_frame: Option<QueuedFrame>,
}

#[derive(Debug, Clone, Copy)]
pub struct QueuedFrame {
    pub generation: u64,
    pub queued_at: Instant,
}

pub const FIRST_RENDER_GENERATION: u64 = 0;

#[derive(Debug)]
pub struct OutputDevice {
    pub token: RegistrationToken,
    pub render_node: Option<DrmNode>,
    pub drm: DrmDevice,
    pub gbm: GbmDevice<DrmDeviceFd>,
    pub allocator: GbmAllocator<DrmDeviceFd>,
    pub drm_scanner: DrmScanner,
    pub surfaces: HashMap<crtc::Handle, Surface>,
}
