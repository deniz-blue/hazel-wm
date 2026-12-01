use std::sync::{Arc, Mutex};

use smithay::{
    output::{Mode, Output, WeakOutput},
    reexports::{
        wayland_protocols_wlr::output_management::v1::server::{
            zwlr_output_configuration_head_v1::{self, ZwlrOutputConfigurationHeadV1},
            zwlr_output_configuration_v1::{self, ZwlrOutputConfigurationV1},
            zwlr_output_head_v1::{self, ZwlrOutputHeadV1},
            zwlr_output_manager_v1::{self, ZwlrOutputManagerV1},
            zwlr_output_mode_v1::{self, ZwlrOutputModeV1},
        },
        wayland_server::{
            Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
            backend::{ClientId, GlobalId},
        },
    },
    utils::{Logical, Physical, Point, Size, Transform},
};
use tracing::{info, warn};

use crate::core::{
    Hazel,
    outputs::{check_output_scale, is_output_ignored},
};

const MANAGER_VERSION: u32 = 4;
const HEAD_DETAILS_SINCE: u32 = 2;

#[derive(Clone, Debug, PartialEq)]
struct HeadState {
    name: String,
    description: String,
    physical_size: Size<i32, smithay::utils::Raw>,
    make: String,
    model: String,
    serial_number: String,
    modes: Vec<Mode>,
    preferred_mode: Option<Mode>,
    enabled: bool,
    current_mode: Option<Mode>,
    position: Point<i32, Logical>,
    transform: Transform,
    scale: f64,
}

impl HeadState {
    fn of(output: &Output) -> Self {
        let properties = output.physical_properties();
        let current_mode = output.current_mode();
        let mut modes = output.modes();
        if let Some(current) = current_mode
            && !modes.contains(&current)
        {
            modes.push(current);
        }
        Self {
            name: output.name(),
            description: output.description(),
            physical_size: properties.size,
            make: properties.make,
            model: properties.model,
            serial_number: properties.serial_number,
            modes,
            preferred_mode: output.preferred_mode(),
            enabled: !is_output_ignored(output),
            current_mode,
            position: output.current_location(),
            transform: output.current_transform(),
            scale: output.current_scale().fractional_scale(),
        }
    }
}

struct AdvertisedHead {
    output: Output,
    head: ZwlrOutputHeadV1,
    modes: Vec<(Mode, ZwlrOutputModeV1)>,
    sent: HeadState,
}

struct BoundManager {
    manager: ZwlrOutputManagerV1,
    heads: Vec<AdvertisedHead>,
}

pub struct OutputManagementState {
    _global: GlobalId,
    managers: Vec<BoundManager>,
    serial: u32,
    advertised_states: Vec<(Output, HeadState)>,
}

impl OutputManagementState {
    pub fn new(display: &DisplayHandle) -> Self {
        Self {
            _global: display.create_global::<Hazel, ZwlrOutputManagerV1, ()>(MANAGER_VERSION, ()),
            managers: Vec::new(),
            serial: 0,
            advertised_states: Vec::new(),
        }
    }
}

#[derive(Debug, Default)]
struct RequestedHeadChanges {
    mode: Option<Mode>,
    position: Option<Point<i32, Logical>>,
    transform: Option<Transform>,
    scale: Option<f64>,
    adaptive_sync: Option<bool>,
}

pub struct ConfigurationHeadData {
    output: WeakOutput,
    changes: Arc<Mutex<RequestedHeadChanges>>,
}

struct ConfiguredHead {
    output: WeakOutput,
    enabled_with: Option<Arc<Mutex<RequestedHeadChanges>>>,
}

#[derive(Default)]
struct PendingConfiguration {
    heads: Vec<ConfiguredHead>,
    used: bool,
}

pub struct ConfigurationData {
    serial: u32,
    pending: Mutex<PendingConfiguration>,
}

struct PlannedOutput {
    output: Output,
    enabled: bool,
    mode: Option<Mode>,
    position: Option<Point<i32, Logical>>,
    transform: Option<Transform>,
    scale: Option<f64>,
}

enum ConfigurationOutcome {
    Succeeded,
    Failed,
    Cancelled,
}

impl GlobalDispatch<ZwlrOutputManagerV1, ()> for Hazel {
    fn bind(state: &mut Self, dh: &DisplayHandle, _: &Client, resource: New<ZwlrOutputManagerV1>, (): &(), data_init: &mut DataInit<'_, Self>) {
        let manager = data_init.init(resource, ());
        state.sync_output_management();
        let management = &mut state.compositor.smithay.output_management;
        let mut bound = BoundManager { manager, heads: Vec::new() };
        for (output, head_state) in &management.advertised_states {
            if let Some(head) = advertise_head(dh, &bound.manager, output, head_state) {
                bound.heads.push(head);
            }
        }
        bound.manager.done(management.serial);
        management.managers.push(bound);
    }
}

impl Dispatch<ZwlrOutputManagerV1, ()> for Hazel {
    fn request(
        state: &mut Self,
        _: &Client,
        manager: &ZwlrOutputManagerV1,
        request: zwlr_output_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwlr_output_manager_v1::Request::CreateConfiguration { id, serial } => {
                data_init.init(id, ConfigurationData { serial, pending: Mutex::default() });
            }
            zwlr_output_manager_v1::Request::Stop => {
                state.forget_output_manager(manager);
                manager.finished();
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, manager: &ZwlrOutputManagerV1, (): &()) {
        state.forget_output_manager(manager);
    }
}

impl Dispatch<ZwlrOutputHeadV1, WeakOutput> for Hazel {
    fn request(
        state: &mut Self,
        _: &Client,
        head: &ZwlrOutputHeadV1,
        request: zwlr_output_head_v1::Request,
        _: &WeakOutput,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let zwlr_output_head_v1::Request::Release = request {
            state.forget_output_head(head);
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, head: &ZwlrOutputHeadV1, _: &WeakOutput) {
        state.forget_output_head(head);
    }
}

impl Dispatch<ZwlrOutputModeV1, Mode> for Hazel {
    fn request(_: &mut Self, _: &Client, _: &ZwlrOutputModeV1, _: zwlr_output_mode_v1::Request, _: &Mode, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}

    fn destroyed(state: &mut Self, _: ClientId, mode: &ZwlrOutputModeV1, _: &Mode) {
        for manager in &mut state.compositor.smithay.output_management.managers {
            for head in &mut manager.heads {
                head.modes.retain(|(_, advertised)| advertised != mode);
            }
        }
    }
}

impl Dispatch<ZwlrOutputConfigurationV1, ConfigurationData> for Hazel {
    fn request(
        state: &mut Self,
        _: &Client,
        configuration: &ZwlrOutputConfigurationV1,
        request: zwlr_output_configuration_v1::Request,
        data: &ConfigurationData,
        _: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        use zwlr_output_configuration_v1::{Error, Request};
        let mut pending = data.pending.lock().expect("configuration lock");
        let is_destroy = matches!(request, Request::Destroy);
        if pending.used && !is_destroy {
            configuration.post_error(Error::AlreadyUsed, "the configuration was already applied or tested");
            return;
        }
        match request {
            Request::EnableHead { id, head } => {
                let Some(output) = head.data::<WeakOutput>().cloned() else { return };
                if pending.heads.iter().any(|configured| configured.output == output) {
                    configuration.post_error(Error::AlreadyConfiguredHead, "the head is already in this configuration");
                    return;
                }
                let changes = Arc::new(Mutex::new(RequestedHeadChanges::default()));
                data_init.init(id, ConfigurationHeadData { output: output.clone(), changes: changes.clone() });
                pending.heads.push(ConfiguredHead { output, enabled_with: Some(changes) });
            }
            Request::DisableHead { head } => {
                let Some(output) = head.data::<WeakOutput>().cloned() else { return };
                if pending.heads.iter().any(|configured| configured.output == output) {
                    configuration.post_error(Error::AlreadyConfiguredHead, "the head is already in this configuration");
                    return;
                }
                pending.heads.push(ConfiguredHead { output, enabled_with: None });
            }
            Request::Apply | Request::Test => {
                pending.used = true;
                let apply = matches!(request, Request::Apply);
                let heads = std::mem::take(&mut pending.heads);
                drop(pending);
                match state.answer_output_configuration(configuration, data.serial, &heads, apply) {
                    Some(ConfigurationOutcome::Succeeded) => configuration.succeeded(),
                    Some(ConfigurationOutcome::Failed) => configuration.failed(),
                    Some(ConfigurationOutcome::Cancelled) => configuration.cancelled(),
                    None => {}
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwlrOutputConfigurationHeadV1, ConfigurationHeadData> for Hazel {
    fn request(
        _: &mut Self,
        _: &Client,
        configuration_head: &ZwlrOutputConfigurationHeadV1,
        request: zwlr_output_configuration_head_v1::Request,
        data: &ConfigurationHeadData,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use zwlr_output_configuration_head_v1::{Error, Request};
        let mut changes = data.changes.lock().expect("configuration head lock");
        let already_set = match request {
            Request::SetMode { mode } => {
                let Some(mode) = mode.data::<Mode>().copied() else { return };
                if data.output.upgrade().is_none_or(|output| !HeadState::of(&output).modes.contains(&mode)) {
                    configuration_head.post_error(Error::InvalidMode, "the mode is not one of this head's");
                    return;
                }
                changes.mode.replace(mode).is_some()
            }
            Request::SetCustomMode { width, height, refresh } => {
                if width <= 0 || height <= 0 || refresh < 0 {
                    configuration_head.post_error(Error::InvalidCustomMode, format!("{width}x{height}@{refresh} is not a mode"));
                    return;
                }
                changes.mode.replace(Mode { size: Size::<i32, Physical>::from((width, height)), refresh }).is_some()
            }
            Request::SetPosition { x, y } => changes.position.replace(Point::from((x, y))).is_some(),
            Request::SetTransform { transform } => {
                let WEnum::Value(transform) = transform else {
                    configuration_head.post_error(Error::InvalidTransform, "unknown transform");
                    return;
                };
                changes.transform.replace(transform.into()).is_some()
            }
            Request::SetScale { scale } => {
                if scale <= 0.0 {
                    configuration_head.post_error(Error::InvalidScale, format!("scale {scale} is not above zero"));
                    return;
                }
                changes.scale.replace(scale).is_some()
            }
            Request::SetAdaptiveSync { state } => {
                let WEnum::Value(state) = state else {
                    configuration_head.post_error(Error::InvalidAdaptiveSyncState, "unknown adaptive sync state");
                    return;
                };
                changes.adaptive_sync.replace(state == zwlr_output_head_v1::AdaptiveSyncState::Enabled).is_some()
            }
            _ => false,
        };
        if already_set {
            configuration_head.post_error(Error::AlreadySet, "the property was already set");
        }
    }
}

fn advertise_head(dh: &DisplayHandle, manager: &ZwlrOutputManagerV1, output: &Output, state: &HeadState) -> Option<AdvertisedHead> {
    let client = manager.client()?;
    let head = client.create_resource::<ZwlrOutputHeadV1, WeakOutput, Hazel>(dh, manager.version(), output.downgrade()).ok()?;
    manager.head(&head);
    head.name(state.name.clone());
    head.description(state.description.clone());
    if state.physical_size.w > 0 && state.physical_size.h > 0 {
        head.physical_size(state.physical_size.w, state.physical_size.h);
    }
    if head.version() >= HEAD_DETAILS_SINCE {
        head.make(state.make.clone());
        head.model(state.model.clone());
        head.serial_number(state.serial_number.clone());
    }
    let mut advertised = AdvertisedHead { output: output.clone(), head, modes: Vec::new(), sent: state.clone() };
    advertise_new_modes(dh, &client, &mut advertised, state);
    send_placement(&advertised, state);
    Some(advertised)
}

fn advertise_new_modes(dh: &DisplayHandle, client: &Client, advertised: &mut AdvertisedHead, state: &HeadState) {
    for mode in &state.modes {
        if advertised.modes.iter().any(|(known, _)| known == mode) {
            continue;
        }
        let Ok(resource) = client.create_resource::<ZwlrOutputModeV1, Mode, Hazel>(dh, advertised.head.version(), *mode) else {
            continue;
        };
        advertised.head.mode(&resource);
        resource.size(mode.size.w, mode.size.h);
        if mode.refresh > 0 {
            resource.refresh(mode.refresh);
        }
        if state.preferred_mode == Some(*mode) {
            resource.preferred();
        }
        advertised.modes.push((*mode, resource));
    }
}

fn send_placement(advertised: &AdvertisedHead, state: &HeadState) {
    let head = &advertised.head;
    head.enabled(i32::from(state.enabled));
    if !state.enabled {
        return;
    }
    if let Some(current) = state.current_mode.and_then(|mode| advertised.modes.iter().find(|(known, _)| *known == mode)) {
        head.current_mode(&current.1);
    }
    head.position(state.position.x, state.position.y);
    head.transform(state.transform.into());
    head.scale(state.scale);
}

fn send_head_changes(dh: &DisplayHandle, advertised: &mut AdvertisedHead, state: &HeadState) {
    if advertised.sent == *state {
        return;
    }
    let Some(client) = advertised.head.client() else { return };
    if advertised.sent.description != state.description {
        advertised.head.description(state.description.clone());
    }
    advertised.modes.retain(|(mode, resource)| {
        let kept = state.modes.contains(mode);
        if !kept {
            resource.finished();
        }
        kept
    });
    advertise_new_modes(dh, &client, advertised, state);
    send_placement(advertised, state);
    advertised.sent = state.clone();
}

fn finish_head(advertised: &AdvertisedHead) {
    for (_, mode) in &advertised.modes {
        mode.finished();
    }
    advertised.head.finished();
}

impl Hazel {
    fn forget_output_manager(&mut self, manager: &ZwlrOutputManagerV1) {
        self.compositor.smithay.output_management.managers.retain(|bound| &bound.manager != manager);
    }

    fn forget_output_head(&mut self, head: &ZwlrOutputHeadV1) {
        for manager in &mut self.compositor.smithay.output_management.managers {
            manager.heads.retain(|advertised| &advertised.head != head);
        }
    }

    pub fn sync_output_management(&mut self) {
        let states: Vec<(Output, HeadState)> = self.compositor.all_outputs.iter().map(|output| (output.clone(), HeadState::of(output))).collect();
        let dh = self.display_handle.clone();
        let management = &mut self.compositor.smithay.output_management;
        if states == management.advertised_states {
            return;
        }
        management.serial = management.serial.wrapping_add(1);
        management.advertised_states = states;
        management.managers.retain(|bound| bound.manager.is_alive());
        for bound in &mut management.managers {
            bound.heads.retain(|advertised| {
                let present = management.advertised_states.iter().any(|(output, _)| *output == advertised.output);
                if !present {
                    finish_head(advertised);
                }
                present
            });
            for (output, state) in &management.advertised_states {
                if let Some(advertised) = bound.heads.iter_mut().find(|advertised| advertised.output == *output) {
                    send_head_changes(&dh, advertised, state);
                } else if let Some(advertised) = advertise_head(&dh, &bound.manager, output, state) {
                    bound.heads.push(advertised);
                }
            }
            bound.manager.done(management.serial);
        }
    }

    fn answer_output_configuration(
        &mut self,
        configuration: &ZwlrOutputConfigurationV1,
        serial: u32,
        heads: &[ConfiguredHead],
        apply: bool,
    ) -> Option<ConfigurationOutcome> {
        self.sync_output_management();
        if serial != self.compositor.smithay.output_management.serial {
            return Some(ConfigurationOutcome::Cancelled);
        }
        let unconfigured = self.compositor.all_outputs.iter().find(|output| !heads.iter().any(|configured| configured.output == **output));
        if let Some(output) = unconfigured {
            configuration.post_error(zwlr_output_configuration_v1::Error::UnconfiguredHead, format!("{} is not in the configuration", output.name()));
            return None;
        }
        let plan = match self.plan_output_configuration(heads) {
            Ok(plan) => plan,
            Err(reason) => {
                warn!("Output configuration from a client failed: {reason}");
                return Some(ConfigurationOutcome::Failed);
            }
        };
        if !apply {
            return Some(ConfigurationOutcome::Succeeded);
        }
        info!("Applying an output configuration from a client");
        Some(match self.apply_output_plan(&plan) {
            Ok(()) => ConfigurationOutcome::Succeeded,
            Err(reason) => {
                warn!("Output configuration from a client failed: {reason}");
                ConfigurationOutcome::Failed
            }
        })
    }

    fn plan_output_configuration(&self, heads: &[ConfiguredHead]) -> Result<Vec<PlannedOutput>, String> {
        heads
            .iter()
            .filter_map(|configured| Some((configured.output.upgrade()?, configured)))
            .map(|(output, configured)| {
                let Some(changes) = &configured.enabled_with else {
                    return Ok(PlannedOutput { output, enabled: false, mode: None, position: None, transform: None, scale: None });
                };
                let changes = changes.lock().expect("configuration head lock");
                if changes.adaptive_sync == Some(true) {
                    return Err(format!("{}: adaptive sync is not supported", output.name()));
                }
                let mode = changes.mode;
                if let Some(mode) = mode {
                    self.backend.check_output_mode(&output, mode).map_err(|reason| format!("{}: {reason}", output.name()))?;
                }
                if let Some(scale) = changes.scale {
                    check_output_scale(scale).map_err(|reason| format!("{}: {reason}", output.name()))?;
                }
                Ok(PlannedOutput { output, enabled: true, mode, position: changes.position, transform: changes.transform, scale: changes.scale })
            })
            .collect()
    }

    fn apply_output_plan(&mut self, plan: &[PlannedOutput]) -> Result<(), String> {
        for planned in plan.iter().filter(|planned| planned.enabled) {
            let output = &planned.output;
            self.set_output_ignored(output, false);
            if let Some(mode) = planned.mode
                && output.current_mode() != Some(mode)
            {
                self.set_output_mode(output, mode)?;
            }
            if let Some(transform) = planned.transform
                && output.current_transform() != transform
            {
                self.set_output_transform(output, transform);
            }
            if let Some(scale) = planned.scale
                && (output.current_scale().fractional_scale() - scale).abs() > f64::EPSILON
            {
                self.set_output_scale(output, scale);
            }
            if let Some(position) = planned.position
                && output.current_location() != position
            {
                self.set_output_position(output, position);
            }
        }
        for planned in plan.iter().filter(|planned| !planned.enabled) {
            self.set_output_ignored(&planned.output, true);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use smithay::output::{PhysicalProperties, Subpixel};

    use super::*;

    #[test]
    fn a_head_lists_its_current_mode_even_when_the_output_does_not() {
        let output = Output::new(
            "winit".to_owned(),
            PhysicalProperties {
                size: (0, 0).into(),
                subpixel: Subpixel::Unknown,
                make: "Smithay".to_owned(),
                model: "Winit".to_owned(),
                serial_number: String::new(),
            },
        );
        let listed = Mode { size: (800, 600).into(), refresh: 60_000 };
        let resized = Mode { size: (1024, 700).into(), refresh: 60_000 };
        output.add_mode(listed);
        output.change_current_state(Some(resized), None, None, Some((10, 20).into()));
        let state = HeadState::of(&output);
        assert_eq!(state.modes, [listed, resized]);
        assert_eq!(state.current_mode, Some(resized));
        assert_eq!(state.position, Point::from((10, 20)));
        assert!(state.enabled);
    }
}
