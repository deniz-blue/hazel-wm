use smithay::{
    output::{Output, WeakOutput},
    reexports::{
        wayland_protocols_wlr::output_power_management::v1::server::{
            zwlr_output_power_manager_v1::{self, ZwlrOutputPowerManagerV1},
            zwlr_output_power_v1::{self, Mode as PowerMode, ZwlrOutputPowerV1},
        },
        wayland_server::{
            Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
            backend::{ClientId, GlobalId},
        },
    },
};

use crate::{
    compositor::Hazel,
    output::{is_output_ignored, is_output_powered},
};

const VERSION: u32 = 1;

struct PowerControl {
    output: Output,
    control: ZwlrOutputPowerV1,
    sent_powered: bool,
}

pub struct OutputPowerState {
    _global: GlobalId,
    controls: Vec<PowerControl>,
}

impl OutputPowerState {
    pub fn new(display: &DisplayHandle) -> Self {
        Self { _global: display.create_global::<Hazel, ZwlrOutputPowerManagerV1, ()>(VERSION, ()), controls: vec![] }
    }
}

const fn power_mode(powered: bool) -> PowerMode {
    if powered { PowerMode::On } else { PowerMode::Off }
}

impl GlobalDispatch<ZwlrOutputPowerManagerV1, ()> for Hazel {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, resource: New<ZwlrOutputPowerManagerV1>, (): &(), data_init: &mut DataInit<'_, Self>) {
        data_init.init(resource, ());
    }
}

impl Dispatch<ZwlrOutputPowerManagerV1, ()> for Hazel {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &ZwlrOutputPowerManagerV1,
        request: zwlr_output_power_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        let zwlr_output_power_manager_v1::Request::GetOutputPower { id, output } = request else { return };
        let output = Output::from_resource(&output).filter(|output| state.compositor.all_outputs.contains(output) && !is_output_ignored(output));
        let weak = output.as_ref().map(Output::downgrade).unwrap_or_default();
        let control = data_init.init(id, weak);
        let Some(output) = output else {
            control.failed();
            return;
        };
        let powered = is_output_powered(&output);
        control.mode(power_mode(powered));
        state.compositor.protocols.output_power.controls.push(PowerControl { output, control, sent_powered: powered });
    }
}

impl Dispatch<ZwlrOutputPowerV1, WeakOutput> for Hazel {
    fn request(
        state: &mut Self,
        _: &Client,
        control: &ZwlrOutputPowerV1,
        request: zwlr_output_power_v1::Request,
        output: &WeakOutput,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let zwlr_output_power_v1::Request::SetMode { mode } = request else { return };
        let powered = match mode {
            WEnum::Value(PowerMode::On) => true,
            WEnum::Value(PowerMode::Off) => false,
            _ => {
                control.post_error(zwlr_output_power_v1::Error::InvalidMode, "unknown power mode");
                return;
            }
        };
        if let Some(output) = output.upgrade() {
            state.set_output_powered(&output, powered);
        }
        state.sync_output_power();
    }

    fn destroyed(state: &mut Self, _: ClientId, control: &ZwlrOutputPowerV1, _: &WeakOutput) {
        state.compositor.protocols.output_power.controls.retain(|known| &known.control != control);
    }
}

impl Hazel {
    pub fn sync_output_power(&mut self) {
        let all_outputs = &self.compositor.all_outputs;
        self.compositor.protocols.output_power.controls.retain_mut(|known| {
            if !known.control.is_alive() {
                return false;
            }
            if !all_outputs.contains(&known.output) || is_output_ignored(&known.output) {
                known.control.failed();
                return false;
            }
            let powered = is_output_powered(&known.output);
            if powered != known.sent_powered {
                known.control.mode(power_mode(powered));
                known.sent_powered = powered;
            }
            true
        });
    }
}
