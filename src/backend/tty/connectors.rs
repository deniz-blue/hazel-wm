use smithay::{
    backend::{
        allocator::{Format, Fourcc, Modifier},
        drm::{DrmNode, compositor::DrmCompositor, exporter::gbm::GbmFramebufferExporter},
    },
    output::{Mode as OutputMode, Output, OutputModeSource},
    reexports::drm::control::{Device as ControlDevice, Mode as DrmMode, ModeTypeFlags, connector, crtc},
};
use smithay_drm_extras::drm_scanner::DrmScanEvent;
use tracing::{error, info, warn};

use super::{
    HazelTtyBackend,
    gamma::CrtcGamma,
    output_device::{FIRST_RENDER_GENERATION, OutputDevice, Surface},
    start_rendering,
};
use crate::{backend::Backend, compositor::Hazel, output::edid::MonitorEdid};

const SUPPORTED_COLOR_FORMATS: [Fourcc; 4] = [Fourcc::Xrgb8888, Fourcc::Xbgr8888, Fourcc::Argb8888, Fourcc::Abgr8888];

pub(super) enum ConnectorChange {
    Connected { output: Output, crtc: crtc::Handle },
    Disconnected(Output),
}

impl HazelTtyBackend {
    pub(super) fn scan_device_connectors(&mut self, node: DrmNode) -> Vec<ConnectorChange> {
        let mut changes = vec![];
        let Some(device) = self.output_devices.get_mut(&node) else {
            error!("scan_device_connectors: device not found");
            return changes;
        };

        let scan_result = match device.drm_scanner.scan_connectors(&device.drm) {
            Ok(r) => r,
            Err(e) => {
                error!("Error scanning connectors on device {node:?}: {e}");
                return changes;
            }
        };

        for event in scan_result {
            match event {
                DrmScanEvent::Connected { connector, crtc: Some(crtc) } => {
                    if let Some(output) = create_connector_output(device, &connector, crtc) {
                        changes.push(ConnectorChange::Connected { output, crtc });
                    }
                }
                DrmScanEvent::Connected { .. } => {
                    info!("Connector connected but no CRTC assigned yet");
                }
                DrmScanEvent::Disconnected { connector, crtc } => {
                    let connector_name = format_connector_name(&connector);
                    info!("Connector disconnected: {connector_name} (CRTC: {crtc:?})");

                    let Some(mut surface) = crtc.and_then(|crtc| device.surfaces.remove(&crtc)) else {
                        continue;
                    };
                    if let Err(e) = surface.compositor.clear() {
                        error!("Error clearing compositor for {connector_name}: {e}");
                    }
                    changes.push(ConnectorChange::Disconnected(surface.output));
                }
            }
        }
        changes
    }
}

impl Hazel {
    pub(super) fn rescan_drm_connectors(&mut self, device_id: u64) {
        let Backend::Udev(tty) = &mut self.backend else {
            return;
        };
        let Ok(node) = DrmNode::from_dev_id(device_id) else {
            return;
        };
        for change in tty.scan_device_connectors(node) {
            match change {
                ConnectorChange::Connected { output, crtc } => {
                    start_rendering(&self.compositor.loop_handle, node, crtc, FIRST_RENDER_GENERATION);
                    self.add_output(&output);
                }
                ConnectorChange::Disconnected(output) => self.unregister_output(&output),
            }
        }
    }
}

fn create_connector_output(device: &mut OutputDevice, connector: &connector::Info, crtc: crtc::Handle) -> Option<Output> {
    let connector_name = format_connector_name(connector);
    info!("Connector connected: {connector_name} (CRTC: {crtc:?})");

    let Some(drm_mode) = pick_mode(connector) else {
        error!("No valid mode for connector {connector_name}");
        return None;
    };

    info!("Picked mode: {}x{}@{}", drm_mode.size().0, drm_mode.size().1, drm_mode.vrefresh());

    let edid = read_edid(&device.drm, connector.handle()).and_then(|blob| MonitorEdid::parse(&blob)).unwrap_or_else(|| {
        warn!("{connector_name} has no readable EDID");
        MonitorEdid::default()
    });
    let (physical_width, physical_height) = connector.size().unwrap_or((0, 0));
    let physical_size = (physical_width as i32, physical_height as i32).into();
    let output = Output::new(connector_name.clone(), edid.physical_properties(physical_size, connector.subpixel().into()));
    edid.remember_on(&output);

    let wl_mode = OutputMode::from(drm_mode);
    output.change_current_state(Some(wl_mode), None, None, None);
    output.set_preferred(wl_mode);
    for mode in connector.modes() {
        output.add_mode(OutputMode::from(*mode));
    }

    let drm_surface = match device.drm.create_surface(crtc, drm_mode, &[connector.handle()]) {
        Ok(s) => s,
        Err(e) => {
            error!("Failed to create DRM surface: {e}");
            return None;
        }
    };

    let render_formats = SUPPORTED_COLOR_FORMATS.iter().map(|&code| Format { code, modifier: Modifier::Invalid });

    let compositor = match DrmCompositor::new(
        OutputModeSource::Auto(output.downgrade()),
        drm_surface,
        None, // auto-detect planes
        device.allocator.clone(),
        GbmFramebufferExporter::new(device.gbm.clone(), device.render_node.into()),
        SUPPORTED_COLOR_FORMATS,
        render_formats,
        device.drm.cursor_size(),
        Some(device.gbm.clone()),
    ) {
        Ok(c) => c,
        Err(e) => {
            error!("Failed to create DRM compositor: {e:?}");
            return None;
        }
    };

    let surface = Surface {
        compositor,
        connector: connector.handle(),
        output: output.clone(),
        gamma: CrtcGamma::new(device.drm.device_fd().clone(), crtc),
        drm_modes: connector.modes().to_vec(),
        render_generation: FIRST_RENDER_GENERATION,
        queued_frame: None,
    };

    device.surfaces.insert(crtc, surface);
    info!("Output created for connector {connector_name}");
    Some(output)
}

fn read_edid(device: &impl ControlDevice, connector: connector::Handle) -> Option<Vec<u8>> {
    device.get_properties(connector).ok()?.into_iter().find_map(|(handle, value)| {
        let property = device.get_property(handle).ok()?;
        if property.name().to_str() != Ok("EDID") {
            return None;
        }
        let blob = property.value_type().convert_value(value).as_blob()?;
        device.get_property_blob(blob).ok()
    })
}

fn pick_mode(connector: &connector::Info) -> Option<DrmMode> {
    let modes = connector.modes();
    modes.iter().find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED)).copied().or_else(|| modes.iter().next().copied())
}

fn format_connector_name(connector: &connector::Info) -> String {
    format!("{}-{}", connector.interface().as_str(), connector.interface_id())
}
