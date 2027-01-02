#[cfg(test)]
mod tests;

use std::{fs::File, os::fd::OwnedFd, path::Path};

use smithay::{
    backend::drm::DrmDeviceFd,
    reexports::wayland_server::DisplayHandle,
    utils::DeviceFd,
    wayland::drm_syncobj::{DrmSyncobjHandler, DrmSyncobjState, supports_syncobj_eventfd},
};
use tracing::info;

use crate::compositor::Hazel;

impl DrmSyncobjHandler for Hazel {
    fn drm_syncobj_state(&mut self) -> Option<&mut DrmSyncobjState> {
        self.compositor.protocols.drm_syncobj_state.as_mut()
    }
}

pub fn open_gpu_device(path: &Path) -> Option<DrmDeviceFd> {
    let file = File::options().read(true).write(true).open(path).ok()?;
    Some(DrmDeviceFd::new(DeviceFd::from(OwnedFd::from(file))))
}

pub fn create_syncobj_global(display_handle: &DisplayHandle, device: DrmDeviceFd) -> Option<DrmSyncobjState> {
    if !supports_syncobj_eventfd(&device) {
        info!("Explicit sync is off: the GPU driver has no syncobj eventfd");
        return None;
    }
    Some(DrmSyncobjState::new::<Hazel>(display_handle, device))
}
