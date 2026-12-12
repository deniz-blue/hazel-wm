use std::io;

use smithay::{
    backend::drm::DrmDeviceFd,
    output::Output,
    reexports::drm::control::{Device as ControlDevice, crtc},
};
use tracing::{debug, warn};

use super::HazelTtyBackend;
use crate::output::gamma::ramp::GammaRamp;

pub trait GammaTable {
    fn size(&self) -> u32;
    fn read(&self, ramp: &mut GammaRamp) -> io::Result<()>;
    fn write(&self, ramp: &GammaRamp) -> io::Result<()>;
}

#[derive(Debug)]
pub struct CrtcGammaTable {
    device: DrmDeviceFd,
    crtc: crtc::Handle,
}

impl CrtcGammaTable {
    pub const fn new(device: DrmDeviceFd, crtc: crtc::Handle) -> Self {
        Self { device, crtc }
    }
}

impl GammaTable for CrtcGammaTable {
    fn size(&self) -> u32 {
        self.device.get_crtc(self.crtc).map_or(0, |info| info.gamma_length())
    }

    fn read(&self, ramp: &mut GammaRamp) -> io::Result<()> {
        self.device.get_gamma(self.crtc, &mut ramp.red, &mut ramp.green, &mut ramp.blue)
    }

    fn write(&self, ramp: &GammaRamp) -> io::Result<()> {
        self.device.set_gamma(self.crtc, &ramp.red, &ramp.green, &ramp.blue)
    }
}

#[derive(Debug)]
pub struct CrtcGamma<T: GammaTable = CrtcGammaTable> {
    table: T,
    original: Option<GammaRamp>,
    paused: bool,
}

impl<T: GammaTable> CrtcGamma<T> {
    pub const fn new(table: T) -> Self {
        Self { table, original: None, paused: false }
    }

    pub fn size(&self) -> u32 {
        self.table.size()
    }

    pub fn apply(&mut self, ramp: Option<&GammaRamp>) -> io::Result<()> {
        if self.paused {
            if ramp.is_none() {
                self.original = None;
            }
            return Ok(());
        }
        match ramp {
            Some(ramp) => {
                if self.original.is_none() {
                    self.original = Some(self.read_current());
                }
                self.table.write(ramp)
            }
            None => self.original.take().map_or(Ok(()), |original| self.table.write(&original)),
        }
    }

    pub fn write_original(&self) -> io::Result<()> {
        self.original.as_ref().map_or(Ok(()), |original| self.table.write(original))
    }

    pub fn pause(&mut self) -> io::Result<()> {
        let written = self.write_original();
        self.paused = true;
        written
    }

    pub const fn resume(&mut self) {
        self.paused = false;
    }

    fn read_current(&self) -> GammaRamp {
        let entries = self.table.size() as usize;
        let mut ramp = GammaRamp::linear(entries);
        if let Err(e) = self.table.read(&mut ramp) {
            debug!("Could not read the current gamma, taking a linear ramp as the original: {e}");
            ramp = GammaRamp::linear(entries);
        }
        ramp
    }
}

impl<T: GammaTable> Drop for CrtcGamma<T> {
    fn drop(&mut self) {
        if let Err(e) = self.write_original() {
            debug!("Could not put the original gamma back: {e}");
        }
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
}

#[cfg(test)]
mod tests {
    use std::{
        cell::{Cell, RefCell},
        io,
        rc::Rc,
    };

    use super::{CrtcGamma, GammaTable};
    use crate::output::gamma::ramp::GammaRamp;

    const ENTRIES: usize = 4;

    #[derive(Debug)]
    struct Hardware {
        ramp: RefCell<GammaRamp>,
        has_master: Cell<bool>,
        writes: Cell<u32>,
    }

    #[derive(Debug, Clone)]
    struct FakeTable(Rc<Hardware>);

    impl GammaTable for FakeTable {
        fn size(&self) -> u32 {
            ENTRIES as u32
        }

        fn read(&self, ramp: &mut GammaRamp) -> io::Result<()> {
            *ramp = self.0.ramp.borrow().clone();
            Ok(())
        }

        fn write(&self, ramp: &GammaRamp) -> io::Result<()> {
            if !self.0.has_master.get() {
                return Err(io::Error::other("not the DRM master"));
            }
            self.0.writes.set(self.0.writes.get() + 1);
            *self.0.ramp.borrow_mut() = ramp.clone();
            Ok(())
        }
    }

    fn dim() -> GammaRamp {
        let mut ramp = GammaRamp::linear(ENTRIES);
        ramp.blue.iter_mut().for_each(|entry| *entry /= 2);
        ramp
    }

    fn night() -> GammaRamp {
        let mut ramp = GammaRamp::linear(ENTRIES);
        ramp.green.iter_mut().for_each(|entry| *entry /= 3);
        ramp
    }

    fn gamma_on_hardware() -> (CrtcGamma<FakeTable>, Rc<Hardware>) {
        let hardware = Rc::new(Hardware { ramp: RefCell::new(GammaRamp::linear(ENTRIES)), has_master: Cell::new(true), writes: Cell::new(0) });
        (CrtcGamma::new(FakeTable(hardware.clone())), hardware)
    }

    #[test]
    fn pausing_puts_the_original_back_while_the_device_still_has_master() {
        let (mut gamma, hardware) = gamma_on_hardware();
        gamma.apply(Some(&dim())).expect("apply");
        assert_eq!(*hardware.ramp.borrow(), dim());
        gamma.pause().expect("pause writes while the device is active");
        hardware.has_master.set(false);
        assert_eq!(*hardware.ramp.borrow(), GammaRamp::linear(ENTRIES));
    }

    #[test]
    fn pausing_with_no_ramp_applied_writes_nothing() {
        let (mut gamma, hardware) = gamma_on_hardware();
        gamma.pause().expect("pause");
        assert_eq!(hardware.writes.get(), 0);
    }

    #[test]
    fn applying_while_paused_touches_nothing_and_the_ramp_goes_on_after_resume() {
        let (mut gamma, hardware) = gamma_on_hardware();
        gamma.pause().expect("pause");
        hardware.has_master.set(false);
        gamma.apply(Some(&dim())).expect("applying while paused is deferred, not an error");
        assert_eq!(hardware.writes.get(), 0);
        hardware.has_master.set(true);
        gamma.resume();
        gamma.apply(Some(&dim())).expect("apply after resume");
        assert_eq!(*hardware.ramp.borrow(), dim());
        gamma.apply(None).expect("restore");
        assert_eq!(*hardware.ramp.borrow(), GammaRamp::linear(ENTRIES));
    }

    #[test]
    fn the_original_survives_a_pause_and_is_not_read_again_from_the_restored_hardware() {
        let (mut gamma, hardware) = gamma_on_hardware();
        gamma.apply(Some(&dim())).expect("apply");
        gamma.pause().expect("pause");
        *hardware.ramp.borrow_mut() = night();
        gamma.resume();
        gamma.apply(Some(&dim())).expect("apply again");
        gamma.apply(None).expect("restore");
        assert_eq!(*hardware.ramp.borrow(), GammaRamp::linear(ENTRIES));
    }

    #[test]
    fn restoring_while_paused_writes_nothing_and_forgets_the_original() {
        let (mut gamma, hardware) = gamma_on_hardware();
        gamma.apply(Some(&dim())).expect("apply");
        gamma.pause().expect("pause");
        hardware.has_master.set(false);
        gamma.apply(None).expect("restoring while paused is already done by the pause");
        hardware.has_master.set(true);
        gamma.resume();
        let writes = hardware.writes.get();
        gamma.apply(None).expect("restore");
        assert_eq!(hardware.writes.get(), writes);
    }

    #[test]
    fn an_original_first_read_after_resume_is_what_the_hardware_holds_then() {
        let (mut gamma, hardware) = gamma_on_hardware();
        gamma.pause().expect("pause");
        gamma.apply(Some(&dim())).expect("deferred");
        *hardware.ramp.borrow_mut() = night();
        gamma.resume();
        gamma.apply(Some(&dim())).expect("apply");
        gamma.apply(None).expect("restore");
        assert_eq!(*hardware.ramp.borrow(), night());
    }
}
