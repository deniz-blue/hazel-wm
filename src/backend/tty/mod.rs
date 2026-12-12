mod client_buffers;
mod connectors;
mod devices;
mod gamma;
pub mod modes;
pub mod output_device;
mod rendering;
mod vblank;

use std::{collections::HashMap, path::PathBuf};

use output_device::OutputDevice;
use smithay::{
    backend::{
        drm::{DrmDeviceFd, DrmNode, NodeType},
        egl::context::ContextPriority,
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::{
            gles::GlesRenderer,
            multigpu::{GpuManager, gbm::GbmGlesBackend},
        },
        session::{
            self, Session,
            libseat::{LibSeatSession, LibSeatSessionNotifier},
        },
        udev::{UdevBackend, UdevEvent, all_gpus, primary_gpu},
    },
    output::Output,
    reexports::{
        calloop::{
            LoopHandle,
            timer::{TimeoutAction, Timer},
        },
        drm::control::crtc,
        input::Libinput,
        wayland_server::DisplayHandle,
    },
    wayland::dmabuf::DmabufState,
};
use tracing::{error, info};

use crate::{
    capture::target::DmabufCaptureSupport,
    compositor::{GlobalHazel, Hazel, HazelEventLoop},
    stall_log::{self, Wakeup, Work},
};

#[derive(Debug)]
pub struct HazelTtyBackend {
    pub session: LibSeatSession,
    pub gpu_manager: GpuManager<GbmGlesBackend<GlesRenderer, DrmDeviceFd>>,
    pub primary_gpu: DrmNode,
    pub output_devices: HashMap<DrmNode, OutputDevice>,
    primary_gpu_capture: Option<DmabufCaptureSupport>,
}

impl HazelTtyBackend {
    pub fn new(display_handle: &DisplayHandle, dmabuf_state: &mut DmabufState, event_loop: &mut HazelEventLoop) -> Result<Self, Box<dyn std::error::Error>> {
        let (session, session_notifier) = LibSeatSession::new()?;
        let seat = &session.seat();
        let udev = UdevBackend::new(seat)?;
        let mut libinput = Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(session.clone().into());
        libinput.udev_assign_seat(seat).map_err(|()| "Failed to assign seat to libinput")?;
        let input_backend = LibinputInputBackend::new(libinput.clone());
        suspend_input_with_session(event_loop, session_notifier, libinput)?;
        forward_input(event_loop, input_backend)?;

        let primary_gpu = choose_primary_gpu(seat)?;
        info!("Using GPU: {primary_gpu}");
        let device_list: Vec<(u64, PathBuf)> = udev.device_list().map(|(id, path)| (id, path.to_owned())).collect();
        let primary_device_id = primary_device_id(&device_list, primary_gpu);
        let gpu_manager = GpuManager::new(GbmGlesBackend::with_context_priority(ContextPriority::High))?;
        watch_udev_events(event_loop, udev)?;
        info!("Initialized Udev backend");

        let mut this = Self { session, gpu_manager, primary_gpu, output_devices: HashMap::new(), primary_gpu_capture: None };
        this.add_devices(&event_loop.handle(), &device_list, primary_device_id);
        this.share_primary_gpu_with_clients(display_handle, dmabuf_state);
        Ok(this)
    }
}

fn start_rendering(loop_handle: &LoopHandle<Hazel>, node: DrmNode, crtc: crtc::Handle, generation: u64) {
    let handle = loop_handle.clone();
    let _ = loop_handle.insert_source(Timer::immediate(), move |due, (), state: &mut Hazel| {
        if let Some(output) = state.backend.as_tty().and_then(|tty| tty.output_on(node, crtc)) {
            stall_log::warn_if_late(Wakeup::RedrawTimer(&output), due.elapsed());
        }
        state.render_tty_output(node, crtc, generation, &handle);
        TimeoutAction::Drop
    });
}

impl HazelTtyBackend {
    fn output_on(&self, node: DrmNode, crtc: crtc::Handle) -> Option<Output> {
        Some(self.output_devices.get(&node)?.surfaces.get(&crtc)?.output.clone())
    }

    pub fn show_output(&mut self, output: &Output, drawn: bool, loop_handle: &LoopHandle<'static, Hazel>) {
        let found = self.output_devices.iter_mut().find_map(|(node, device)| {
            device.surfaces.iter_mut().find(|(_, surface)| surface.output == *output).map(|(crtc, surface)| (*node, *crtc, surface))
        });
        let Some((node, crtc, surface)) = found else { return };
        surface.render_generation += 1;
        surface.queued_frame = None;
        if drawn {
            start_rendering(loop_handle, node, crtc, surface.render_generation);
        } else if let Err(e) = surface.compositor.clear() {
            error!("Could not switch off {}: {e}", output.name());
        }
    }
}

fn suspend_input_with_session(
    event_loop: &HazelEventLoop,
    session_notifier: LibSeatSessionNotifier,
    mut libinput: Libinput,
) -> Result<(), Box<dyn std::error::Error>> {
    event_loop.handle().insert_source(session_notifier, move |event, (), state| match event {
        session::Event::ActivateSession => {
            if libinput.resume().is_err() {
                error!("Failed to resume libinput!");
            }
            state.set_gamma_again();

            info!("Session activated");
        }
        session::Event::PauseSession => {
            libinput.suspend();
            if let Some(tty) = state.backend.as_tty() {
                tty.write_original_gammas();
            }
            info!("Session paused");
        }
    })?;
    Ok(())
}

fn forward_input(event_loop: &HazelEventLoop, input_backend: LibinputInputBackend) -> Result<(), Box<dyn std::error::Error>> {
    event_loop.handle().insert_source(input_backend, move |event, (), state| {
        if let Err(e) = stall_log::warn_if_slow(Work::InputEvent, || GlobalHazel::execute(state, |hazel| hazel.process_input(event))) {
            error!("Error processing input event: {e}");
        }
    })?;
    Ok(())
}

fn choose_primary_gpu(seat: &str) -> Result<DrmNode, Box<dyn std::error::Error>> {
    let preferred_gpu = primary_gpu(seat)?.and_then(|x| DrmNode::from_path(x).ok()?.node_with_type(NodeType::Render)?.ok());
    Ok(match preferred_gpu {
        Some(node) => node,
        None => all_gpus(seat)?.into_iter().find_map(|x| DrmNode::from_path(x).ok()).ok_or("no GPU found")?,
    })
}

fn primary_device_id(device_list: &[(u64, PathBuf)], primary_gpu: DrmNode) -> Option<u64> {
    let primary_node = primary_gpu.node_with_type(NodeType::Primary).and_then(std::result::Result::ok);
    device_list
        .iter()
        .map(|(device_id, _)| *device_id)
        .find(|device_id| primary_node.is_some_and(|primary_node| *device_id == primary_node.dev_id()) || *device_id == primary_gpu.dev_id())
}

fn watch_udev_events(event_loop: &HazelEventLoop, udev: UdevBackend) -> Result<(), Box<dyn std::error::Error>> {
    event_loop.handle().insert_source(udev, move |event, _, state| match event {
        UdevEvent::Added { device_id, path } => {
            info!("[UDEV] Device added: {device_id} at path {path:?}");
        }
        UdevEvent::Changed { device_id } => {
            info!("[UDEV] Device changed: {device_id}");
            GlobalHazel::execute(state, |hazel| hazel.rescan_drm_connectors(device_id));
        }
        UdevEvent::Removed { device_id } => {
            info!("[UDEV] Device removed: {device_id}");
        }
    })?;
    Ok(())
}
