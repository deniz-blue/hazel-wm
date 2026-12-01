use std::sync::{Arc, Mutex};

use smithay::{
    output::{Output, WeakOutput},
    reexports::{
        wayland_protocols_wlr::output_management::v1::server::zwlr_output_configuration_v1::{self, ZwlrOutputConfigurationV1},
        wayland_server::{Client, DataInit, Dispatch, DisplayHandle, Resource},
    },
};
use tracing::{info, warn};

use super::configuration_head::{ConfigurationHeadData, RequestedHeadChanges};
use crate::core::{Hazel, outputs::check_output_scale};

struct ConfiguredHead {
    output: WeakOutput,
    enabled_with: Option<Arc<Mutex<RequestedHeadChanges>>>,
}

#[derive(Default)]
struct PendingConfiguration {
    heads: Vec<ConfiguredHead>,
    used: bool,
}

pub(super) struct ConfigurationData {
    serial: u32,
    pending: Mutex<PendingConfiguration>,
}

impl ConfigurationData {
    pub(super) fn new(serial: u32) -> Self {
        Self { serial, pending: Mutex::default() }
    }
}

struct PlannedOutput {
    output: Output,
    enabled_with: Option<RequestedHeadChanges>,
}

enum ConfigurationOutcome {
    Succeeded,
    Failed,
    Cancelled,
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

impl Hazel {
    fn answer_output_configuration(
        &mut self,
        configuration: &ZwlrOutputConfigurationV1,
        serial: u32,
        heads: &[ConfiguredHead],
        apply: bool,
    ) -> Option<ConfigurationOutcome> {
        self.sync_output_management();
        if serial != self.compositor.protocols.output_management.serial {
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
                    return Ok(PlannedOutput { output, enabled_with: None });
                };
                let changes = *changes.lock().expect("configuration head lock");
                if changes.adaptive_sync == Some(true) {
                    return Err(format!("{}: adaptive sync is not supported", output.name()));
                }
                if let Some(mode) = changes.mode {
                    self.backend.check_output_mode(&output, mode).map_err(|reason| format!("{}: {reason}", output.name()))?;
                }
                if let Some(scale) = changes.scale {
                    check_output_scale(scale).map_err(|reason| format!("{}: {reason}", output.name()))?;
                }
                Ok(PlannedOutput { output, enabled_with: Some(changes) })
            })
            .collect()
    }

    fn apply_output_plan(&mut self, plan: &[PlannedOutput]) -> Result<(), String> {
        for (output, changes) in plan.iter().filter_map(|planned| Some((&planned.output, planned.enabled_with?))) {
            self.set_output_ignored(output, false);
            if let Some(mode) = changes.mode
                && output.current_mode() != Some(mode)
            {
                self.set_output_mode(output, mode)?;
            }
            if let Some(transform) = changes.transform
                && output.current_transform() != transform
            {
                self.set_output_transform(output, transform);
            }
            if let Some(scale) = changes.scale
                && (output.current_scale().fractional_scale() - scale).abs() > f64::EPSILON
            {
                self.set_output_scale(output, scale);
            }
            if let Some(position) = changes.position
                && output.current_location() != position
            {
                self.set_output_position(output, position);
            }
        }
        for planned in plan.iter().filter(|planned| planned.enabled_with.is_none()) {
            self.set_output_ignored(&planned.output, true);
        }
        Ok(())
    }
}
