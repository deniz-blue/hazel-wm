use std::io;

use smithay::{
    backend::drm::DrmDeviceFd,
    output::Output,
    reexports::drm::control::{Device as ControlDevice, crtc},
};
use tracing::{debug, warn};

use super::HazelTtyBackend;
use crate::output::gamma::ramp::GammaRamp;

#[derive(Debug)]
pub struct CrtcGamma {
    device: DrmDeviceFd,
    crtc: crtc::Handle,
    original: Option<GammaRamp>,
}

impl CrtcGamma {
    pub const fn new(device: DrmDeviceFd, crtc: crtc::Handle) -> Self {
        Self { device, crtc, original: None }
    }

    pub fn size(&self) -> u32 {
        self.device.get_crtc(self.crtc).map_or(0, |info| info.gamma_length())
    }

    pub fn apply(&mut self, ramp: Option<&GammaRamp>) -> io::Result<()> {
        match ramp {
            Some(ramp) => {
                if self.original.is_none() {
                    self.original = Some(self.read_current());
                }
                self.write(ramp)
            }
            None => self.original.take().map_or(Ok(()), |original| self.write(&original)),
        }
    }

    pub fn write_original(&self) {
        if let Some(original) = &self.original
            && let Err(e) = self.write(original)
        {
            debug!("Could not put the original gamma back on {:?}: {e}", self.crtc);
        }
    }

    fn read_current(&self) -> GammaRamp {
        let entries = self.size() as usize;
        let mut ramp = GammaRamp::linear(entries);
        if let Err(e) = self.device.get_gamma(self.crtc, &mut ramp.red, &mut ramp.green, &mut ramp.blue) {
            debug!("Could not read the gamma of {:?}, taking a linear ramp as the original: {e}", self.crtc);
            ramp = GammaRamp::linear(entries);
        }
        ramp
    }

    fn write(&self, ramp: &GammaRamp) -> io::Result<()> {
        self.device.set_gamma(self.crtc, &ramp.red, &ramp.green, &ramp.blue)
    }
}

impl Drop for CrtcGamma {
    fn drop(&mut self) {
        self.write_original();
    }
}

impl HazelTtyBackend {
    fn gamma_of(&mut self, output: &Output) -> Option<&mut CrtcGamma> {
        self.output_devices
            .values_mut()
            .flat_map(|device| device.surfaces.values_mut())
            .find(|surface| surface.output == *output)
            .map(|surface| &mut surface.gamma)
    }

    pub fn gamma_size(&mut self, output: &Output) -> u32 {
        self.gamma_of(output).map_or(0, |gamma| gamma.size())
    }

    pub fn set_gamma(&mut self, output: &Output, ramp: &GammaRamp) -> Result<(), String> {
        let gamma = self.gamma_of(output).ok_or_else(|| format!("{} has no gamma to set", output.name()))?;
        gamma.apply(Some(ramp)).map_err(|e| format!("could not set the gamma of {}: {e}", output.name()))
    }

    pub fn restore_gamma(&mut self, output: &Output) {
        if let Some(Err(e)) = self.gamma_of(output).map(|gamma| gamma.apply(None)) {
            warn!("Could not restore the gamma of {}: {e}", output.name());
        }
    }

    pub fn write_original_gammas(&self) {
        for surface in self.output_devices.values().flat_map(|device| device.surfaces.values()) {
            surface.gamma.write_original();
        }
    }
}
