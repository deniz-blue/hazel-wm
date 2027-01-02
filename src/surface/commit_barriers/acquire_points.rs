use smithay::{
    reexports::{
        calloop::RegistrationToken,
        wayland_server::{Client, Resource, protocol::wl_surface::WlSurface},
    },
    wayland::{
        compositor::{Barrier, with_states},
        drm_syncobj::{DrmSyncPoint, DrmSyncobjCachedState},
    },
};

pub struct AcquireWait {
    pub surface: WlSurface,
    pub client: Client,
    pub reached: Barrier,
    pub point_watch: RegistrationToken,
}

#[derive(Default)]
pub struct AcquireWaits(Vec<AcquireWait>);

impl AcquireWaits {
    pub fn add(&mut self, wait: AcquireWait) {
        self.0.push(wait);
    }

    pub fn take(&mut self, reached: &Barrier) -> Option<AcquireWait> {
        let index = self.0.iter().position(|wait| wait.reached == *reached)?;
        Some(self.0.swap_remove(index))
    }

    pub fn take_of_destroyed_surfaces(&mut self) -> Vec<AcquireWait> {
        self.0.extract_if(.., |wait| !wait.surface.is_alive()).collect()
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

pub fn pending_acquire_point(surface: &WlSurface) -> Option<DrmSyncPoint> {
    with_states(surface, |states| states.cached_state.get::<DrmSyncobjCachedState>().pending().acquire_point.clone())
}
