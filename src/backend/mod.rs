use smithay::{
    backend::{drm::DrmDeviceFd, session::Session},
    output::{Mode, Output},
    reexports::{calloop::LoopHandle, wayland_server::DisplayHandle},
    wayland::dmabuf::DmabufState,
};

use crate::{
    backend::{tty::HazelTtyBackend, winit::HazelWinitBackend},
    capture::target::DmabufCaptureSupport,
    compositor::{Hazel, HazelEventLoop, state::HazelCompositor},
    output::{check_virtual_output_mode, gamma::ramp::GammaRamp, is_output_drawn, is_virtual_output},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum BackendKind {
    Tty,
    Nested,
}

impl BackendKind {
    pub fn for_environment() -> Self {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() { Self::Nested } else { Self::Tty }
    }
}

#[derive(Debug)]
pub enum Backend {
    Winit(HazelWinitBackend),
    Udev(Box<HazelTtyBackend>),
    #[cfg(test)]
    Headless {
        requested_vt_switches: Vec<u32>,
        gamma: HeadlessGamma,
        probe_results_to_wait_for: u32,
    },
}

#[cfg(test)]
#[derive(Debug, Default)]
pub struct HeadlessGamma {
    pub size: u32,
    pub applied: std::collections::HashMap<String, GammaRamp>,
}

mod outputs;
pub mod tty;
pub mod winit;

#[derive(Debug, PartialEq, Eq)]
pub enum ModeChange {
    Applied,
    Requested,
}

impl Backend {
    pub fn create_winit(
        display_handle: &DisplayHandle,
        dmabuf_state: &mut DmabufState,
        event_loop: &mut HazelEventLoop,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self::Winit(HazelWinitBackend::new(display_handle, dmabuf_state, event_loop)?))
    }

    pub fn create_tty(
        display_handle: &DisplayHandle,
        dmabuf_state: &mut DmabufState,
        event_loop: &mut HazelEventLoop,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self::Udev(Box::new(HazelTtyBackend::new(display_handle, dmabuf_state, event_loop)?)))
    }

    pub fn rendering_gpu_device(&self) -> Option<DrmDeviceFd> {
        match self {
            Self::Winit(backend) => backend.rendering_gpu_device.clone(),
            Self::Udev(backend) => backend.primary_gpu_device(),
            #[cfg(test)]
            Self::Headless { .. } => None,
        }
    }

    pub fn switch_vt(&mut self, vt: u32) -> Result<(), Box<dyn std::error::Error>> {
        match self {
            Self::Udev(backend) => backend.session.change_vt(vt as i32)?,
            Self::Winit(_) => {}
            #[cfg(test)]
            Self::Headless { requested_vt_switches, .. } => requested_vt_switches.push(vt),
        }

        Ok(())
    }

    pub fn request_output_mode(&mut self, output: &Output, mode: Mode) -> Result<ModeChange, String> {
        match self {
            Self::Winit(backend) => backend.request_mode(mode),
            Self::Udev(_) if is_virtual_output(output) => check_virtual_output_mode(output, mode).map(|()| ModeChange::Applied),
            Self::Udev(backend) => backend.use_mode(output, mode),
            #[cfg(test)]
            Self::Headless { .. } => {
                output.change_current_state(Some(mode), None, None, None);
                Ok(ModeChange::Applied)
            }
        }
    }

    pub fn show_output(&mut self, output: &Output, drawn: bool, loop_handle: &LoopHandle<'static, Hazel>) {
        if let Self::Udev(backend) = self {
            backend.show_output(output, drawn, loop_handle);
        }
    }

    pub fn serve_virtual_output_captures(&mut self, compositor: &mut HazelCompositor, output: &Output, is_main: bool) {
        if let Self::Udev(backend) = self {
            backend.serve_virtual_output_captures(compositor, output, is_main);
        }
    }

    pub fn check_output_mode(&self, output: &Output, mode: Mode) -> Result<(), String> {
        match self {
            Self::Winit(_) => winit::check_window_size(mode.size),
            Self::Udev(_) if is_virtual_output(output) => check_virtual_output_mode(output, mode),
            Self::Udev(backend) => backend.drm_mode_for(output, mode).map(|_| ()),
            #[cfg(test)]
            Self::Headless { .. } => Ok(()),
        }
    }

    pub fn probe_results_to_wait_for(&self, output: &Output) -> u32 {
        match self {
            Self::Winit(_) => 0,
            Self::Udev(backend) => backend.probe_results_to_wait_for(output),
            #[cfg(test)]
            Self::Headless { probe_results_to_wait_for, .. } => *probe_results_to_wait_for,
        }
    }

    pub fn gamma_size(&mut self, output: &Output) -> u32 {
        match self {
            Self::Winit(_) => 0,
            Self::Udev(backend) => backend.gamma_size(output),
            #[cfg(test)]
            Self::Headless { gamma, .. } => gamma.size,
        }
    }

    pub fn set_gamma(&mut self, output: &Output, ramp: &GammaRamp) -> Result<(), String> {
        match self {
            Self::Winit(_) => Err(format!("{} has no gamma to set", output.name())),
            Self::Udev(backend) => backend.set_gamma(output, ramp),
            #[cfg(test)]
            Self::Headless { gamma, .. } => {
                gamma.applied.insert(output.name(), ramp.clone());
                Ok(())
            }
        }
    }

    pub fn restore_gamma(&mut self, output: &Output) {
        match self {
            Self::Winit(_) => {}
            Self::Udev(backend) => backend.restore_gamma(output),
            #[cfg(test)]
            Self::Headless { gamma, .. } => {
                gamma.applied.remove(&output.name());
            }
        }
    }

    pub fn as_tty(&mut self) -> Option<&mut HazelTtyBackend> {
        match self {
            Self::Udev(backend) => Some(backend),
            Self::Winit(_) => None,
            #[cfg(test)]
            Self::Headless { .. } => None,
        }
    }
}

impl Backend {
    pub const fn window_output(&self) -> Option<&Output> {
        match self {
            Self::Winit(backend) => Some(&backend.output),
            Self::Udev(_) => None,
            #[cfg(test)]
            Self::Headless { .. } => None,
        }
    }

    pub fn can_capture(&self, output: &Output, is_in_layout: bool) -> bool {
        match self {
            Self::Winit(backend) => is_in_layout || backend.output == *output,
            Self::Udev(_) => is_in_layout && is_output_drawn(output),
            #[cfg(test)]
            Self::Headless { .. } => is_in_layout && is_output_drawn(output),
        }
    }

    pub fn dmabuf_capture_support(&self, output: &Output) -> Option<&DmabufCaptureSupport> {
        match self {
            Self::Winit(backend) => backend.dmabuf_capture.as_ref(),
            Self::Udev(backend) => backend.dmabuf_capture_support(output),
            #[cfg(test)]
            Self::Headless { .. } => None,
        }
    }
}
