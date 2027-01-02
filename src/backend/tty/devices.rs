use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use smithay::{
    backend::{
        allocator::gbm::{GbmAllocator, GbmBufferFlags, GbmDevice},
        drm::{DrmDevice, DrmDeviceFd, DrmEvent, DrmNode, NodeType},
        egl::{EGLDevice, EGLDisplay},
        session::Session,
    },
    reexports::{calloop::LoopHandle, rustix::fs::OFlags},
    utils::DeviceFd,
};
use smithay_drm_extras::drm_scanner::DrmScanner;
use tracing::{debug, error, warn};

use super::{HazelTtyBackend, connectors::ConnectorChange, frame_schedule::FrameSchedule, output_device::OutputDevice, probing::ProbeStage, start_rendering};
use crate::compositor::Hazel;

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
                if let Some(meta) = *meta {
                    state.finish_tty_flip(node, crtc, meta, &handle);
                }
            }
            DrmEvent::Error(error) => warn!("DRM error: {error}"),
        })?;

        let device = OutputDevice {
            token,
            render_node,
            drm,
            gbm,
            allocator,
            drm_scanner: DrmScanner::new(),
            probe_stage: ProbeStage::default(),
            surfaces: HashMap::new(),
        };

        self.output_devices.insert(node, device);

        for change in self.probe_connectors_blocking(node) {
            if let ConnectorChange::Connected { crtc, .. } = change {
                start_rendering(loop_handle, node, crtc, FrameSchedule::FIRST_GENERATION);
            }
        }

        Ok(())
    }
}
