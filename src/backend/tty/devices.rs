use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Duration,
};

use smithay::{
    backend::{
        allocator::gbm::{GbmAllocator, GbmBufferFlags, GbmDevice},
        drm::{DrmDevice, DrmDeviceFd, DrmEvent, DrmEventMetadata, DrmEventTime, DrmNode, NodeType},
        egl::{EGLDevice, EGLDisplay},
        session::Session,
    },
    output::Output,
    reexports::{calloop::LoopHandle, drm::control::crtc, rustix::fs::OFlags},
    utils::{Clock, DeviceFd, Monotonic},
};
use smithay_drm_extras::drm_scanner::DrmScanner;
use tracing::{debug, error, warn};

use super::{
    HazelTtyBackend,
    connectors::ConnectorChange,
    output_device::{FIRST_RENDER_GENERATION, OutputDevice},
    start_rendering,
};
use crate::{
    backend::Backend,
    core::{Hazel, output::refresh_interval, stall_log},
};

impl HazelTtyBackend {
    pub(super) fn add_devices(&mut self, loop_handle: &LoopHandle<'static, Hazel>, device_list: &[(u64, PathBuf)], primary_device_id: Option<u64>) {
        let primary_device = device_list.iter().find(|(device_id, _)| Some(*device_id) == primary_device_id);
        if let Some((device_id, path)) = primary_device
            && let Err(e) = self.on_device_added(loop_handle, *device_id, path)
        {
            error!("Failed to initialize primary DRM device: {e}");
        }

        for (device_id, path) in device_list {
            if Some(*device_id) == primary_device_id {
                continue;
            }

            if DrmNode::from_dev_id(*device_id).is_err() {
                error!("Skipping device {device_id}: failed to get DRM node");
                continue;
            }

            if let Err(e) = self.on_device_added(loop_handle, *device_id, path) {
                error!("Error adding device {device_id}: {e}");
            }
        }
    }

    fn on_device_added(&mut self, loop_handle: &LoopHandle<Hazel>, device_id: u64, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let node = DrmNode::from_dev_id(device_id)?;

        if node.ty() != NodeType::Primary {
            debug!("Device {device_id} is not a primary node, skipping");
            return Ok(());
        }

        let openflags = OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK;
        let fd = self.session.open(path, openflags)?;
        let drm_fd = DrmDeviceFd::new(DeviceFd::from(fd));

        let (drm, drm_notifier) = DrmDevice::new(drm_fd.clone(), true)?;
        let gbm = GbmDevice::new(drm_fd)?;

        let mut try_initialize_gpu = || {
            let display = unsafe { EGLDisplay::new(gbm.clone())? };
            let egl_device = EGLDevice::device_for_display(&display)?;

            let render_node = egl_device.try_get_render_node().ok().flatten().unwrap_or(node);

            self.gpu_manager.as_mut().add_node(render_node, gbm.clone())?;

            Ok::<_, Box<dyn std::error::Error>>(render_node)
        };

        let render_node = try_initialize_gpu().map_err(|err| format!("no render node available for device {node}: {err}"))?;
        debug!("got render node: {render_node}");
        let gbm_flags = GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT;
        let allocator = GbmAllocator::new(gbm.clone(), gbm_flags);

        let handle = loop_handle.clone();
        let token = loop_handle.insert_source(drm_notifier, move |event, meta, state| match event {
            DrmEvent::VBlank(crtc) => {
                let (Some(meta), Backend::Udev(tty)) = (*meta, &mut state.backend) else {
                    return;
                };
                let Some((output, next_generation)) = tty.on_vblank(node, crtc, meta) else {
                    return;
                };
                state.release_latched_fifo_barriers(&output);
                if let Some(generation) = next_generation {
                    start_rendering(&handle, node, crtc, generation);
                }
            }
            DrmEvent::Error(error) => warn!("DRM error: {error}"),
        })?;

        let device = OutputDevice { token, render_node: Some(render_node), drm, gbm, allocator, drm_scanner: DrmScanner::new(), surfaces: HashMap::new() };

        self.output_devices.insert(node, device);

        for change in self.scan_device_connectors(node) {
            if let ConnectorChange::Connected { crtc, .. } = change {
                start_rendering(loop_handle, node, crtc, FIRST_RENDER_GENERATION);
            }
        }

        Ok(())
    }

    fn on_vblank(&mut self, node: DrmNode, crtc: crtc::Handle, meta: DrmEventMetadata) -> Option<(Output, Option<u64>)> {
        let surface = self.output_devices.get_mut(&node)?.surfaces.get_mut(&crtc)?;
        let _ = surface.compositor.frame_submitted();
        let frame = surface.queued_frame.take();
        if let Some(frame) = frame {
            let due = frame.queued_at + refresh_interval(&surface.output);
            stall_log::warn_if_vblank_late(&surface.output, due.elapsed(), time_since(meta.time));
        }
        let next_generation = frame.map(|frame| frame.generation).filter(|generation| *generation == surface.render_generation);
        Some((surface.output.clone(), next_generation))
    }
}

fn time_since(stamp: DrmEventTime) -> Duration {
    match stamp {
        DrmEventTime::Monotonic(stamp) => Duration::from(Clock::<Monotonic>::new().now()).saturating_sub(stamp),
        DrmEventTime::Realtime(stamp) => stamp.elapsed().unwrap_or_default(),
    }
}
