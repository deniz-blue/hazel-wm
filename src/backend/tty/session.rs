use smithay::{
    backend::{drm::DrmNode, session},
    reexports::{calloop::LoopHandle, drm::control::crtc, input::Libinput},
};
use tracing::{debug, error, info};

use super::{HazelTtyBackend, connectors::ConnectorChange, output_device::Surface, start_rendering};
use crate::{
    backend::Backend,
    compositor::{GlobalHazel, Hazel, HazelEventLoop},
    output::is_output_drawn,
};

pub(super) fn follow_session(
    event_loop: &HazelEventLoop,
    session_notifier: session::libseat::LibSeatSessionNotifier,
    mut libinput: Libinput,
) -> Result<(), Box<dyn std::error::Error>> {
    event_loop.handle().insert_source(session_notifier, move |event, (), state| match event {
        session::Event::ActivateSession => {
            if libinput.resume().is_err() {
                error!("Failed to resume libinput!");
            }
            state.activate_tty_session();
            info!("Session activated");
        }
        session::Event::PauseSession => {
            GlobalHazel::execute(state, Hazel::release_held_inputs);
            libinput.suspend();
            if let Some(tty) = state.backend.as_tty() {
                tty.pause_devices();
            }
            info!("Session paused");
        }
    })?;
    Ok(())
}

struct ResumedDevice {
    node: DrmNode,
    frames: Vec<(crtc::Handle, u64)>,
    changes: Vec<ConnectorChange>,
}

impl HazelTtyBackend {
    fn pause_devices(&mut self) {
        for device in self.output_devices.values_mut() {
            for surface in device.surfaces.values_mut() {
                if let Err(e) = surface.gamma.pause() {
                    debug!("Could not put the original gamma back on {} before pausing: {e}", surface.output.name());
                }
            }
            device.drm.pause();
        }
    }

    fn resume_devices(&mut self) -> Vec<ResumedDevice> {
        let nodes: Vec<DrmNode> = self.output_devices.keys().copied().collect();
        nodes.into_iter().filter_map(|node| self.resume_device(node)).collect()
    }

    fn resume_device(&mut self, node: DrmNode) -> Option<ResumedDevice> {
        let device = self.output_devices.get_mut(&node)?;
        if let Err(e) = device.drm.activate(false) {
            error!("Could not activate DRM device {node}: {e}");
            return None;
        }
        let frames = device.surfaces.iter_mut().filter_map(|(crtc, surface)| Some((*crtc, surface.resume()?))).collect();
        Some(ResumedDevice { node, frames, changes: self.scan_device_connectors(node) })
    }
}

impl Surface {
    fn resume(&mut self) -> Option<u64> {
        let frame_in_flight = self.frames.has_queued_frame();
        let generation = self.frames.restart();
        self.gamma.resume();
        let drawn = is_output_drawn(&self.output);
        // `reset_state` leaves a flip queued before the pause pending, and the vblank that would finish it may never come.
        let reset = if frame_in_flight || !drawn { self.compositor.clear() } else { self.compositor.reset_state() };
        if let Err(e) = reset {
            error!("Could not reset {} after the session returned: {e}", self.output.name());
        }
        self.compositor.reset_buffers();
        drawn.then_some(generation)
    }
}

impl Hazel {
    pub(super) fn activate_tty_session(&mut self) {
        let Backend::Udev(tty) = &mut self.backend else { return };
        for resumed in tty.resume_devices() {
            start_frames(&self.compositor.loop_handle, resumed.node, &resumed.frames);
            self.apply_connector_changes(resumed.node, resumed.changes);
        }
        self.set_gamma_again();
    }
}

fn start_frames(loop_handle: &LoopHandle<Hazel>, node: DrmNode, frames: &[(crtc::Handle, u64)]) {
    for (crtc, generation) in frames {
        start_rendering(loop_handle, node, *crtc, *generation);
    }
}
