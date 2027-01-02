mod protocol;
pub mod ramp;
#[cfg(test)]
mod tests;

use smithay::{
    output::Output,
    reexports::{
        wayland_protocols_wlr::gamma_control::v1::server::{
            zwlr_gamma_control_manager_v1::ZwlrGammaControlManagerV1, zwlr_gamma_control_v1::ZwlrGammaControlV1,
        },
        wayland_server::{DisplayHandle, backend::GlobalId},
    },
};
use tracing::warn;

use crate::{compositor::Hazel, output::unplugging::is_output_unplugged};
use ramp::GammaRamp;

const VERSION: u32 = 1;

struct GammaControl {
    output: Output,
    resource: ZwlrGammaControlV1,
    size: u32,
    ramp: Option<GammaRamp>,
}

pub struct OutputGammaState {
    _global: GlobalId,
    controls: Vec<GammaControl>,
}

impl OutputGammaState {
    pub fn new(display: &DisplayHandle) -> Self {
        Self { _global: display.create_global::<Hazel, ZwlrGammaControlManagerV1, ()>(VERSION, ()), controls: vec![] }
    }

    fn position_of(&self, resource: &ZwlrGammaControlV1) -> Option<usize> {
        self.controls.iter().position(|known| &known.resource == resource)
    }
}

impl Hazel {
    fn start_gamma_control(&mut self, resource: ZwlrGammaControlV1, output: Option<Output>) {
        let Some(output) = output else {
            resource.failed();
            return;
        };
        let size = self.backend.gamma_size(&output);
        let controls = &mut self.compositor.protocols.output_gamma.controls;
        if size == 0 || controls.iter().any(|known| known.output == output) {
            resource.failed();
            return;
        }
        resource.gamma_size(size);
        controls.push(GammaControl { output, resource, size, ramp: None });
    }

    fn apply_gamma_from_control(&mut self, resource: &ZwlrGammaControlV1, ramp: GammaRamp) {
        let gamma = &mut self.compositor.protocols.output_gamma;
        let Some(index) = gamma.position_of(resource) else { return };
        let output = gamma.controls[index].output.clone();
        if is_output_unplugged(&output) {
            gamma.controls[index].ramp = Some(ramp);
            return;
        }
        match self.backend.set_gamma(&output, &ramp) {
            Ok(()) => self.compositor.protocols.output_gamma.controls[index].ramp = Some(ramp),
            Err(e) => {
                warn!("{e}");
                self.end_gamma_control(resource);
                resource.failed();
            }
        }
    }

    fn end_gamma_control(&mut self, resource: &ZwlrGammaControlV1) {
        let gamma = &mut self.compositor.protocols.output_gamma;
        let Some(index) = gamma.position_of(resource) else { return };
        let control = gamma.controls.remove(index);
        self.backend.restore_gamma(&control.output);
    }

    pub fn end_gamma_controls_on(&mut self, output: &Output) {
        let ended: Vec<ZwlrGammaControlV1> =
            self.compositor.protocols.output_gamma.controls.iter().filter(|known| known.output == *output).map(|known| known.resource.clone()).collect();
        for resource in ended {
            self.end_gamma_control(&resource);
            resource.failed();
        }
    }

    pub fn set_gamma_again(&mut self) {
        let ramps: Vec<(Output, GammaRamp)> = self
            .compositor
            .protocols
            .output_gamma
            .controls
            .iter()
            .filter(|known| !is_output_unplugged(&known.output))
            .filter_map(|known| Some((known.output.clone(), known.ramp.clone()?)))
            .collect();
        for (output, ramp) in ramps {
            if let Err(e) = self.backend.set_gamma(&output, &ramp) {
                warn!("{e}");
            }
        }
    }

    pub fn set_gamma_on_replugged_output(&mut self, output: &Output) {
        let Some(control) = self.compositor.protocols.output_gamma.controls.iter().find(|known| known.output == *output) else { return };
        let (size, ramp) = (control.size, control.ramp.clone());
        if self.backend.gamma_size(output) != size {
            self.end_gamma_controls_on(output);
        } else if let Some(ramp) = ramp
            && let Err(e) = self.backend.set_gamma(output, &ramp)
        {
            warn!("{e}");
        }
    }
}
