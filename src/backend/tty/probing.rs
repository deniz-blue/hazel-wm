use std::{cell::Cell, collections::HashMap, io, thread, time::Instant};

use smithay::{
    backend::drm::DrmNode,
    output::Output,
    reexports::{
        calloop::{
            channel,
            timer::{TimeoutAction, Timer},
        },
        drm::control::{self, connector},
    },
};
use tracing::{error, info};

use super::{HazelTtyBackend, connectors::ConnectorChange};
use crate::{
    compositor::{Hazel, HazelEventLoop},
    stall_log::{self, Work},
};

#[derive(Debug)]
pub struct ProbedConnectors {
    listed: Vec<connector::Handle>,
    read: HashMap<connector::Handle, connector::Info>,
}

impl ProbedConnectors {
    fn probe(device: &impl control::Device) -> io::Result<Self> {
        let listed = device.resource_handles()?.connectors().to_vec();
        let read = listed.iter().filter_map(|&handle| Some((handle, device.get_connector(handle, true).ok()?))).collect();
        Ok(Self { listed, read })
    }

    pub(super) fn plugged_in(&self) -> impl Iterator<Item = &connector::Info> {
        self.listed.iter().filter_map(|handle| self.read.get(handle)).filter(|connector| connector.state() == connector::State::Connected)
    }

    pub(super) fn is_unplugged(&self, handle: connector::Handle) -> bool {
        means_unplugged(self.listed.contains(&handle), self.read.get(&handle).map(connector::Info::state))
    }
}

// A DisplayPort MST connector leaves the device's list when it is unplugged, without ever reading as disconnected.
fn means_unplugged(listed: bool, state: Option<connector::State>) -> bool {
    !listed || state == Some(connector::State::Disconnected)
}

struct UnpluggedFrom(Cell<DrmNode>);

pub(super) fn remember_gpu_of_unplugged(output: &Output, node: DrmNode) {
    output.user_data().get_or_insert(|| UnpluggedFrom(Cell::new(node))).0.set(node);
}

fn gpu_of_unplugged(output: &Output) -> Option<DrmNode> {
    output.user_data().get::<UnpluggedFrom>().map(|from| from.0.get())
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ProbeStage {
    #[default]
    Idle,
    Due,
    Running,
    RunningAndDueAgain,
}

impl ProbeStage {
    const fn results_until_up_to_date(self) -> u32 {
        match self {
            Self::Idle => 0,
            Self::Due | Self::Running => 1,
            Self::RunningAndDueAgain => 2,
        }
    }

    fn make_due(&mut self) -> bool {
        let needs_a_start = *self == Self::Idle;
        *self = match self {
            Self::Idle | Self::Due => Self::Due,
            Self::Running | Self::RunningAndDueAgain => Self::RunningAndDueAgain,
        };
        needs_a_start
    }

    fn finish(&mut self) -> bool {
        let needs_a_start = *self == Self::RunningAndDueAgain;
        *self = if needs_a_start { Self::Due } else { Self::Idle };
        needs_a_start
    }
}

#[derive(Debug)]
pub struct FinishedProbe {
    node: DrmNode,
    noticed_at: Instant,
    probed: io::Result<ProbedConnectors>,
}

pub(super) fn receive_finished_probes(event_loop: &HazelEventLoop) -> Result<channel::Sender<FinishedProbe>, Box<dyn std::error::Error>> {
    let (sender, receiver) = channel::channel();
    event_loop.handle().insert_source(receiver, |event, (), state| {
        if let channel::Event::Msg(finished) = event {
            state.finish_connector_probe(finished);
        }
    })?;
    Ok(sender)
}

impl HazelTtyBackend {
    pub(super) fn probe_connectors_blocking(&mut self, node: DrmNode) -> Vec<ConnectorChange> {
        let Some(device) = self.output_devices.get(&node) else { return vec![] };
        let fd = device.drm.device_fd().clone();
        match stall_log::warn_if_slow(Work::ConnectorProbe, || ProbedConnectors::probe(&fd)) {
            Ok(probed) => self.update_surfaces(node, &probed, &|_, _| None),
            Err(e) => {
                error!("Error probing connectors on device {node:?}: {e}");
                vec![]
            }
        }
    }

    pub fn probe_results_to_wait_for(&self, output: &Output) -> u32 {
        let device = gpu_of_unplugged(output).and_then(|node| self.output_devices.get(&node));
        device.map_or(0, |device| device.probe_stage.results_until_up_to_date())
    }

    fn start_probe_thread(&mut self, node: DrmNode) -> io::Result<()> {
        let Some(device) = self.output_devices.get_mut(&node) else { return Ok(()) };
        let noticed_at = device.change_noticed_at.take().unwrap_or_else(Instant::now);
        if !device.drm.is_active() {
            device.probe_stage = ProbeStage::Idle;
            return Ok(());
        }
        let fd = device.drm.device_fd().clone();
        let sender = self.finished_probes.clone();
        thread::Builder::new().name("connector-probe".to_owned()).spawn(move || {
            let _ = sender.send(FinishedProbe { node, noticed_at, probed: ProbedConnectors::probe(&fd) });
        })?;
        device.probe_stage = ProbeStage::Running;
        Ok(())
    }
}

impl Hazel {
    pub(super) fn probe_connectors(&mut self, node: DrmNode) {
        let Some(device) = self.backend.as_tty().and_then(|tty| tty.output_devices.get_mut(&node)) else { return };
        device.change_noticed_at.get_or_insert_with(Instant::now);
        if device.probe_stage.make_due() {
            self.start_probe_after_due_frames(node);
        }
    }

    fn start_probe_after_due_frames(&mut self, node: DrmNode) {
        // The kernel holds its connection lock for as long as it probes, and a modeset waits for that lock.
        let inserted = self.compositor.loop_handle.insert_source(Timer::immediate(), move |_, (), state: &mut Self| {
            if let Some(tty) = state.backend.as_tty()
                && let Err(e) = tty.start_probe_thread(node)
            {
                error!("Could not start probing the connectors of {node:?}: {e}");
                state.abandon_connector_probe(node);
            }
            TimeoutAction::Drop
        });
        if let Err(e) = inserted {
            error!("Could not schedule a connector probe of {node:?}: {e}");
            self.abandon_connector_probe(node);
        }
    }

    fn abandon_connector_probe(&mut self, node: DrmNode) {
        if let Some(device) = self.backend.as_tty().and_then(|tty| tty.output_devices.get_mut(&node)) {
            device.probe_stage = ProbeStage::Idle;
            device.change_noticed_at = None;
        }
        self.recheck_overdue_outputs(0, |output| gpu_of_unplugged(output) == Some(node));
    }

    fn finish_connector_probe(&mut self, FinishedProbe { node, noticed_at, probed }: FinishedProbe) {
        let compositor = &self.compositor;
        let Some(tty) = self.backend.as_tty() else { return };
        let Some(device) = tty.output_devices.get_mut(&node) else { return };
        let due_again = device.probe_stage.finish();
        if !device.drm.is_active() {
            info!("Dropping a connector probe of {node:?} that ended while the session was away");
            device.probe_stage = ProbeStage::Idle;
            return;
        }
        match probed {
            Ok(probed) => {
                let changes = tty.update_surfaces(node, &probed, &|connector, edid| compositor.unplugged_output_showing(connector, edid));
                self.apply_connector_changes(node, changes, noticed_at);
            }
            Err(e) => error!("Error probing connectors on device {node:?}: {e}"),
        }
        self.recheck_overdue_outputs(1, |output| gpu_of_unplugged(output) == Some(node));
        if due_again {
            self.start_probe_after_due_frames(node);
        }
    }
}

#[cfg(test)]
mod tests {
    use smithay::reexports::drm::control::connector::State;

    use super::{ProbeStage, means_unplugged};

    #[test]
    fn a_connector_that_left_the_list_or_reads_disconnected_is_unplugged() {
        assert!(means_unplugged(false, None));
        assert!(means_unplugged(true, Some(State::Disconnected)));
    }

    #[test]
    fn a_listed_connector_that_is_connected_unknown_or_unreadable_is_left_alone() {
        assert!(!means_unplugged(true, Some(State::Connected)));
        assert!(!means_unplugged(true, Some(State::Unknown)));
        assert!(!means_unplugged(true, None));
    }

    #[test]
    fn asking_again_before_the_probe_starts_adds_nothing() {
        let mut stage = ProbeStage::Idle;
        assert!(stage.make_due());
        assert!(!stage.make_due());
        assert_eq!(stage, ProbeStage::Due);
    }

    #[test]
    fn any_number_of_hotplugs_during_a_probe_make_one_more_after_it() {
        let mut stage = ProbeStage::Running;
        assert!(!stage.make_due());
        assert!(!stage.make_due());
        assert!(stage.finish());
        assert_eq!(stage, ProbeStage::Due);
    }

    #[test]
    fn a_running_probe_answers_unless_another_change_followed_it() {
        assert_eq!(ProbeStage::Idle.results_until_up_to_date(), 0);
        assert_eq!(ProbeStage::Due.results_until_up_to_date(), 1);
        assert_eq!(ProbeStage::Running.results_until_up_to_date(), 1);
        assert_eq!(ProbeStage::RunningAndDueAgain.results_until_up_to_date(), 2);
    }

    #[test]
    fn a_probe_nothing_interrupted_leaves_none_due() {
        let mut stage = ProbeStage::Running;
        assert!(!stage.finish());
        assert_eq!(stage, ProbeStage::Idle);
    }
}
