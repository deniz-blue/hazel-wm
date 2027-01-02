use std::{
    collections::HashMap,
    io,
    os::fd::{AsFd, BorrowedFd},
    thread,
};

use smithay::{
    backend::drm::{DrmDeviceFd, DrmNode},
    reexports::{
        calloop::{
            channel,
            timer::{TimeoutAction, Timer},
        },
        drm::{
            self,
            control::{self, Device as _, connector},
        },
    },
};
use tracing::{error, info};

use super::{HazelTtyBackend, connectors::ConnectorChange};
use crate::{
    compositor::{Hazel, HazelEventLoop},
    stall_log::{self, Work},
};

#[derive(Debug)]
pub struct ProbedDevice {
    fd: DrmDeviceFd,
    connectors: HashMap<connector::Handle, connector::Info>,
}

impl ProbedDevice {
    fn probe(fd: DrmDeviceFd) -> io::Result<Self> {
        let connectors = fd.resource_handles()?.connectors().iter().filter_map(|&handle| Some((handle, fd.get_connector(handle, true).ok()?))).collect();
        Ok(Self { fd, connectors })
    }
}

impl AsFd for ProbedDevice {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }
}

impl drm::Device for ProbedDevice {}

impl control::Device for ProbedDevice {
    fn get_connector(&self, handle: connector::Handle, _: bool) -> io::Result<connector::Info> {
        self.connectors.get(&handle).cloned().ok_or_else(|| io::ErrorKind::NotFound.into())
    }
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
    probed: io::Result<ProbedDevice>,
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
        match stall_log::warn_if_slow(Work::ConnectorProbe, || ProbedDevice::probe(fd)) {
            Ok(probed) => self.update_surfaces(node, &probed),
            Err(e) => {
                error!("Error probing connectors on device {node:?}: {e}");
                vec![]
            }
        }
    }

    fn start_probe_thread(&mut self, node: DrmNode) {
        let Some(device) = self.output_devices.get_mut(&node) else { return };
        if !device.drm.is_active() {
            device.probe_stage = ProbeStage::Idle;
            return;
        }
        let fd = device.drm.device_fd().clone();
        let sender = self.finished_probes.clone();
        let spawned = thread::Builder::new().name("connector-probe".to_owned()).spawn(move || {
            let _ = sender.send(FinishedProbe { node, probed: ProbedDevice::probe(fd) });
        });
        device.probe_stage = match spawned {
            Ok(_) => ProbeStage::Running,
            Err(e) => {
                error!("Could not start probing the connectors of {node:?}: {e}");
                ProbeStage::Idle
            }
        };
    }
}

impl Hazel {
    pub(super) fn probe_connectors(&mut self, node: DrmNode) {
        let Some(device) = self.backend.as_tty().and_then(|tty| tty.output_devices.get_mut(&node)) else { return };
        if device.probe_stage.make_due() {
            self.start_probe_after_due_frames(node);
        }
    }

    fn start_probe_after_due_frames(&mut self, node: DrmNode) {
        // The kernel holds its connection lock for as long as it probes, and a modeset waits for that lock.
        let inserted = self.compositor.loop_handle.insert_source(Timer::immediate(), move |_, (), state: &mut Self| {
            if let Some(tty) = state.backend.as_tty() {
                tty.start_probe_thread(node);
            }
            TimeoutAction::Drop
        });
        if let Err(e) = inserted {
            error!("Could not schedule a connector probe of {node:?}: {e}");
        }
    }

    fn finish_connector_probe(&mut self, FinishedProbe { node, probed }: FinishedProbe) {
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
                let changes = tty.update_surfaces(node, &probed);
                self.apply_connector_changes(node, changes);
            }
            Err(e) => error!("Error probing connectors on device {node:?}: {e}"),
        }
        if due_again {
            self.start_probe_after_due_frames(node);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ProbeStage;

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
    fn a_probe_nothing_interrupted_leaves_none_due() {
        let mut stage = ProbeStage::Running;
        assert!(!stage.finish());
        assert_eq!(stage, ProbeStage::Idle);
    }
}
