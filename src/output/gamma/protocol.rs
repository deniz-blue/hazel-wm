use std::{
    fs::File,
    os::{fd::OwnedFd, unix::fs::FileExt},
};

use smithay::{
    output::Output,
    reexports::{
        wayland_protocols_wlr::gamma_control::v1::server::{
            zwlr_gamma_control_manager_v1::{self, ZwlrGammaControlManagerV1},
            zwlr_gamma_control_v1::{self, ZwlrGammaControlV1},
        },
        wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, backend::ClientId},
    },
};

use super::ramp::GammaRamp;
use crate::{compositor::Hazel, output::is_output_ignored};

enum UnusableRamp {
    WrongSize,
    Unreadable,
}

fn read_ramp(fd: OwnedFd, entries_per_channel: usize) -> Result<GammaRamp, UnusableRamp> {
    let file = File::from(fd);
    let metadata = file.metadata().map_err(|_| UnusableRamp::Unreadable)?;
    let expected = GammaRamp::byte_length(entries_per_channel);
    if !metadata.is_file() || metadata.len() != expected as u64 {
        return Err(UnusableRamp::WrongSize);
    }
    let mut bytes = vec![0; expected];
    file.read_exact_at(&mut bytes, 0).map_err(|_| UnusableRamp::Unreadable)?;
    GammaRamp::from_bytes(&bytes, entries_per_channel).ok_or(UnusableRamp::WrongSize)
}

impl GlobalDispatch<ZwlrGammaControlManagerV1, ()> for Hazel {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, resource: New<ZwlrGammaControlManagerV1>, (): &(), data_init: &mut DataInit<'_, Self>) {
        data_init.init(resource, ());
    }
}

impl Dispatch<ZwlrGammaControlManagerV1, ()> for Hazel {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &ZwlrGammaControlManagerV1,
        request: zwlr_gamma_control_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        let zwlr_gamma_control_manager_v1::Request::GetGammaControl { id, output } = request else { return };
        let output = Output::from_resource(&output).filter(|output| state.compositor.all_outputs.contains(output) && !is_output_ignored(output));
        let control = data_init.init(id, ());
        state.start_gamma_control(control, output);
    }
}

impl Dispatch<ZwlrGammaControlV1, ()> for Hazel {
    fn request(
        state: &mut Self,
        _: &Client,
        control: &ZwlrGammaControlV1,
        request: zwlr_gamma_control_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let zwlr_gamma_control_v1::Request::SetGamma { fd } = request else { return };
        let Some(index) = state.compositor.protocols.output_gamma.position_of(control) else { return };
        let output = state.compositor.protocols.output_gamma.controls[index].output.clone();
        match read_ramp(fd, state.backend.gamma_size(&output) as usize) {
            Ok(ramp) => state.apply_gamma_from_control(control, ramp),
            Err(UnusableRamp::WrongSize) => {
                control.post_error(zwlr_gamma_control_v1::Error::InvalidGamma, "the gamma table must be three ramps of gamma_size 16-bit entries");
            }
            Err(UnusableRamp::Unreadable) => {
                state.end_gamma_control(control);
                control.failed();
            }
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, control: &ZwlrGammaControlV1, (): &()) {
        state.end_gamma_control(control);
    }
}
