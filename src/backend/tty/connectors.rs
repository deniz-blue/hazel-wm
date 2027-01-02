use std::time::Instant;

use smithay::{
    backend::{
        allocator::{Format, Fourcc, Modifier},
        drm::{DrmNode, compositor::DrmCompositor, exporter::gbm::GbmFramebufferExporter},
    },
    output::{Mode as OutputMode, Output, OutputModeSource},
    reexports::drm::control::{Device as ControlDevice, Mode as DrmMode, ModeTypeFlags, connector, crtc},
};
use tracing::{error, info, warn};

use super::{
    HazelTtyBackend,
    frame_schedule::FrameSchedule,
    gamma::{CrtcGamma, CrtcGammaTable},
    modes::closest_mode,
    output_device::{OutputDevice, Surface},
    probing::{ProbedConnectors, remember_gpu_of_unplugged},
    start_rendering,
};
use crate::{
    backend::Backend,
    compositor::Hazel,
    output::{edid::MonitorEdid, unplugging::remember_screen_edid},
    stall_log::{self, Work},
};

const SUPPORTED_COLOR_FORMATS: [Fourcc; 4] = [Fourcc::Xrgb8888, Fourcc::Xbgr8888, Fourcc::Argb8888, Fourcc::Abgr8888];

pub(super) type KeptOutput<'a> = &'a dyn Fn(&str, Option<&[u8]>) -> Option<Output>;

pub(super) enum ConnectorChange {
    Connected { output: Output, crtc: crtc::Handle },
    Disconnected(Output),
}

impl HazelTtyBackend {
    pub(super) fn update_surfaces(&mut self, node: DrmNode, probed: &ProbedConnectors, kept_output: KeptOutput) -> Vec<ConnectorChange> {
        let Some(device) = self.output_devices.get_mut(&node) else {
            error!("update_surfaces: device not found");
            return vec![];
        };
        let mut changes = remove_unplugged_surfaces(node, device, probed);
        changes.extend(add_plugged_in_surfaces(device, probed, kept_output));
        changes
    }
}

fn remove_unplugged_surfaces(node: DrmNode, device: &mut OutputDevice, probed: &ProbedConnectors) -> Vec<ConnectorChange> {
    let unplugged: Vec<crtc::Handle> = device.surfaces.iter().filter(|(_, surface)| probed.is_unplugged(surface.connector)).map(|(crtc, _)| *crtc).collect();
    let mut changes = vec![];
    for crtc in unplugged {
        let Some(mut surface) = device.surfaces.remove(&crtc) else { continue };
        let output = surface.output.clone();
        info!("Connector disconnected: {} (CRTC: {crtc:?})", output.name());
        stall_log::warn_if_slow(Work::OutputTeardown(&output), move || {
            if let Err(e) = surface.compositor.clear() {
                error!("Error clearing compositor for {}: {e}", surface.output.name());
            }
        });
        remember_gpu_of_unplugged(&output, node);
        changes.push(ConnectorChange::Disconnected(output));
    }
    changes
}

fn add_plugged_in_surfaces(device: &mut OutputDevice, probed: &ProbedConnectors, kept_output: KeptOutput) -> Vec<ConnectorChange> {
    let mut new: Vec<&connector::Info> =
        probed.plugged_in().filter(|connector| device.surfaces.values().all(|surface| surface.connector != connector.handle())).collect();
    new.sort_by_key(|connector| connector.current_encoder().is_none());
    let mut changes = vec![];
    for connector in new {
        let Some(crtc) = free_crtc_for(&device.drm, connector, |crtc| device.surfaces.contains_key(&crtc)) else {
            info!("Connector connected but no CRTC is free for it");
            continue;
        };
        let connector_name = format_connector_name(connector);
        let created = stall_log::warn_if_slow(Work::OutputSetup(&connector_name), || create_connector_output(device, connector, crtc, kept_output));
        if let Some(output) = created {
            changes.push(ConnectorChange::Connected { output, crtc });
        }
    }
    changes
}

fn free_crtc_for(device: &impl ControlDevice, connector: &connector::Info, is_taken: impl Fn(crtc::Handle) -> bool) -> Option<crtc::Handle> {
    let resources = device.resource_handles().ok()?;
    let encoder = |handle| device.get_encoder(handle).ok();
    let current = connector.current_encoder().and_then(encoder).and_then(|encoder| encoder.crtc());
    let possible = connector.encoders().iter().filter_map(|&handle| encoder(handle)).flat_map(|encoder| resources.filter_crtcs(encoder.possible_crtcs()));
    current.into_iter().chain(possible).find(|&crtc| !is_taken(crtc))
}

impl Hazel {
    pub(super) fn rescan_drm_connectors(&mut self, device_id: u64) {
        let Backend::Udev(tty) = &mut self.backend else {
            return;
        };
        let Ok(node) = DrmNode::from_dev_id(device_id) else {
            return;
        };
        if !tty.output_devices.get(&node).is_some_and(|device| device.drm.is_active()) {
            info!("Not rescanning connectors while the session is away, resume rescans them");
            return;
        }
        self.probe_connectors(node);
    }

    pub(super) fn apply_connector_changes(&mut self, node: DrmNode, changes: Vec<ConnectorChange>, noticed_at: Instant) {
        for crtc in self.register_connector_changes(changes, noticed_at) {
            start_rendering(&self.compositor.loop_handle, node, crtc, FrameSchedule::FIRST_GENERATION);
        }
    }

    fn register_connector_changes(&mut self, changes: Vec<ConnectorChange>, noticed_at: Instant) -> Vec<crtc::Handle> {
        let mut connected = vec![];
        for change in changes {
            match change {
                ConnectorChange::Connected { output, crtc } => {
                    self.plug_in_output(&output, noticed_at);
                    connected.push(crtc);
                }
                ConnectorChange::Disconnected(output) => self.unplug_output(&output, noticed_at),
            }
        }
        connected
    }
}

fn create_connector_output(device: &mut OutputDevice, connector: &connector::Info, crtc: crtc::Handle, kept_output: KeptOutput) -> Option<Output> {
    let connector_name = format_connector_name(connector);
    info!("Connector connected: {connector_name} (CRTC: {crtc:?})");

    let Some(preferred_mode) = pick_mode(connector) else {
        error!("No valid mode for connector {connector_name}");
        return None;
    };

    let blob = read_edid(&device.drm, connector.handle());
    let output = kept_output(&connector_name, blob.as_deref()).unwrap_or_else(|| new_connector_output(&connector_name, connector, blob));
    let drm_mode = output.current_mode().and_then(|mode| closest_mode(connector.modes(), mode)).unwrap_or(preferred_mode);
    info!("Picked mode: {}x{}@{}", drm_mode.size().0, drm_mode.size().1, drm_mode.vrefresh());
    offer_modes(&output, connector.modes(), preferred_mode, drm_mode);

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
        gamma: CrtcGamma::new(CrtcGammaTable::new(device.drm.device_fd().clone(), crtc)),
        drm_modes: connector.modes().to_vec(),
        frames: FrameSchedule::new(),
    };

    device.surfaces.insert(crtc, surface);
    info!("Output created for connector {connector_name}");
    Some(output)
}

fn new_connector_output(connector_name: &str, connector: &connector::Info, blob: Option<Vec<u8>>) -> Output {
    let edid = blob.as_deref().and_then(MonitorEdid::parse).unwrap_or_else(|| {
        warn!("{connector_name} has no readable EDID");
        MonitorEdid::default()
    });
    let (physical_width, physical_height) = connector.size().unwrap_or((0, 0));
    let physical_size = (physical_width as i32, physical_height as i32).into();
    let output = Output::new(connector_name.to_owned(), edid.physical_properties(physical_size, connector.subpixel().into()));
    edid.remember_on(&output);
    remember_screen_edid(&output, blob);
    output
}

fn offer_modes(output: &Output, offered: &[DrmMode], preferred: DrmMode, current: DrmMode) {
    let offered: Vec<OutputMode> = offered.iter().map(|&mode| OutputMode::from(mode)).collect();
    for gone in output.modes().into_iter().filter(|mode| !offered.contains(mode)) {
        output.delete_mode(gone);
    }
    for mode in offered {
        output.add_mode(mode);
    }
    output.set_preferred(OutputMode::from(preferred));
    output.change_current_state(Some(OutputMode::from(current)), None, None, None);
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

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use smithay::{
        output::{Mode, Output, PhysicalProperties, Subpixel},
        reexports::drm::control::{crtc, from_u32},
    };

    use super::ConnectorChange;
    use crate::compositor::headless_session::HeadlessHazel;

    fn monitor(name: &str) -> Output {
        let output = Output::new(
            name.to_owned(),
            PhysicalProperties { size: (0, 0).into(), subpixel: Subpixel::Unknown, make: String::new(), model: String::new(), serial_number: String::new() },
        );
        output.change_current_state(Some(Mode { size: (1920, 1080).into(), refresh: 60_000 }), None, None, None);
        output
    }

    fn crtc(id: u32) -> crtc::Handle {
        from_u32(id).expect("crtc handle")
    }

    fn output_names(server: &HeadlessHazel) -> Vec<String> {
        server.hazel.compositor.all_outputs.iter().map(Output::name).collect()
    }

    #[test]
    fn a_monitor_plugged_in_while_away_becomes_an_output_and_asks_for_a_first_frame() {
        let mut server = HeadlessHazel::start();
        let plugged_in = monitor("DP-2");
        let connected =
            server.execute(|hazel| hazel.register_connector_changes(vec![ConnectorChange::Connected { output: plugged_in, crtc: crtc(41) }], Instant::now()));
        assert_eq!(output_names(&server), ["DP-2"]);
        assert_eq!(connected, [crtc(41)]);
    }

    #[test]
    fn a_monitor_unplugged_while_away_stops_being_an_output() {
        let mut server = HeadlessHazel::start();
        let kept = server.add_output("DP-1", 640, 480);
        let unplugged = server.add_output("DP-2", 640, 480);
        server.execute(|hazel| hazel.set_disconnect_delay(&unplugged, Duration::ZERO));
        let connected = server.execute(|hazel| hazel.register_connector_changes(vec![ConnectorChange::Disconnected(unplugged)], Instant::now()));
        assert_eq!(output_names(&server), [kept.name()]);
        assert_eq!(connected, []);
    }

    #[test]
    fn lua_hears_of_monitors_that_changed_while_away() {
        let mut server = HeadlessHazel::start();
        let unplugged = server.add_output("DP-2", 640, 480);
        server.execute(|hazel| hazel.set_disconnect_delay(&unplugged, Duration::ZERO));
        server
            .execute(|hazel| {
                let heard = "heard = '' for _, name in ipairs({ 'added', 'removed' }) do wm.outputs:on(name, function() heard = heard .. name .. #wm.outputs .. ' ' end) end";
                hazel.lua.lua.load(heard).exec()
            })
            .unwrap();

        let changes = vec![ConnectorChange::Disconnected(unplugged), ConnectorChange::Connected { output: monitor("DP-3"), crtc: crtc(41) }];
        server.hazel.compositor.loop_handle.insert_idle(move |hazel| {
            hazel.register_connector_changes(changes, Instant::now());
        });
        server.turn();

        assert_eq!(server.hazel.lua.lua.globals().get::<String>("heard").unwrap(), "removed1 added1 ");
    }

    #[test]
    fn one_monitor_swapped_for_another_while_away_is_one_removal_and_one_addition() {
        let mut server = HeadlessHazel::start();
        let old = server.add_output("HDMI-A-1", 640, 480);
        server.execute(|hazel| hazel.set_disconnect_delay(&old, Duration::ZERO));
        let new = monitor("DP-3");
        server.execute(|hazel| {
            hazel.register_connector_changes(
                vec![ConnectorChange::Disconnected(old), ConnectorChange::Connected { output: new, crtc: crtc(42) }],
                Instant::now(),
            )
        });
        assert_eq!(output_names(&server), ["DP-3"]);
    }
}
