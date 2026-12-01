mod configuration;
mod configuration_head;
mod heads;

use configuration::ConfigurationData;
use heads::{AdvertisedHead, HeadState, advertise_head, finish_head, send_head_changes};
use smithay::{
    output::{Mode, Output, WeakOutput},
    reexports::{
        wayland_protocols_wlr::output_management::v1::server::{
            zwlr_output_head_v1::{self, ZwlrOutputHeadV1},
            zwlr_output_manager_v1::{self, ZwlrOutputManagerV1},
            zwlr_output_mode_v1::{self, ZwlrOutputModeV1},
        },
        wayland_server::{
            Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
            backend::{ClientId, GlobalId},
        },
    },
};

use crate::core::Hazel;

const MANAGER_VERSION: u32 = 4;

struct BoundManager {
    manager: ZwlrOutputManagerV1,
    heads: Vec<AdvertisedHead>,
}

pub struct OutputManagementState {
    _global: GlobalId,
    managers: Vec<BoundManager>,
    serial: u32,
    advertised_states: Vec<(Output, HeadState)>,
}

impl OutputManagementState {
    pub fn new(display: &DisplayHandle) -> Self {
        Self {
            _global: display.create_global::<Hazel, ZwlrOutputManagerV1, ()>(MANAGER_VERSION, ()),
            managers: Vec::new(),
            serial: 0,
            advertised_states: Vec::new(),
        }
    }
}

impl GlobalDispatch<ZwlrOutputManagerV1, ()> for Hazel {
    fn bind(state: &mut Self, dh: &DisplayHandle, _: &Client, resource: New<ZwlrOutputManagerV1>, (): &(), data_init: &mut DataInit<'_, Self>) {
        let manager = data_init.init(resource, ());
        state.sync_output_management();
        let management = &mut state.compositor.protocols.output_management;
        let mut bound = BoundManager { manager, heads: Vec::new() };
        for (output, head_state) in &management.advertised_states {
            if let Some(head) = advertise_head(dh, &bound.manager, output, head_state) {
                bound.heads.push(head);
            }
        }
        bound.manager.done(management.serial);
        management.managers.push(bound);
    }
}

impl Dispatch<ZwlrOutputManagerV1, ()> for Hazel {
    fn request(
        state: &mut Self,
        _: &Client,
        manager: &ZwlrOutputManagerV1,
        request: zwlr_output_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwlr_output_manager_v1::Request::CreateConfiguration { id, serial } => {
                data_init.init(id, ConfigurationData::new(serial));
            }
            zwlr_output_manager_v1::Request::Stop => {
                state.forget_output_manager(manager);
                manager.finished();
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, manager: &ZwlrOutputManagerV1, (): &()) {
        state.forget_output_manager(manager);
    }
}

impl Dispatch<ZwlrOutputHeadV1, WeakOutput> for Hazel {
    fn request(
        state: &mut Self,
        _: &Client,
        head: &ZwlrOutputHeadV1,
        request: zwlr_output_head_v1::Request,
        _: &WeakOutput,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let zwlr_output_head_v1::Request::Release = request {
            state.forget_output_head(head);
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, head: &ZwlrOutputHeadV1, _: &WeakOutput) {
        state.forget_output_head(head);
    }
}

impl Dispatch<ZwlrOutputModeV1, Mode> for Hazel {
    fn request(_: &mut Self, _: &Client, _: &ZwlrOutputModeV1, _: zwlr_output_mode_v1::Request, _: &Mode, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}

    fn destroyed(state: &mut Self, _: ClientId, mode: &ZwlrOutputModeV1, _: &Mode) {
        for manager in &mut state.compositor.protocols.output_management.managers {
            for head in &mut manager.heads {
                head.modes.retain(|(_, advertised)| advertised != mode);
            }
        }
    }
}

impl Hazel {
    fn forget_output_manager(&mut self, manager: &ZwlrOutputManagerV1) {
        self.compositor.protocols.output_management.managers.retain(|bound| &bound.manager != manager);
    }

    fn forget_output_head(&mut self, head: &ZwlrOutputHeadV1) {
        for manager in &mut self.compositor.protocols.output_management.managers {
            manager.heads.retain(|advertised| &advertised.head != head);
        }
    }

    pub fn sync_output_management(&mut self) {
        let states: Vec<(Output, HeadState)> = self.compositor.all_outputs.iter().map(|output| (output.clone(), HeadState::of(output))).collect();
        let dh = self.display_handle.clone();
        let management = &mut self.compositor.protocols.output_management;
        if states == management.advertised_states {
            return;
        }
        management.serial = management.serial.wrapping_add(1);
        management.advertised_states = states;
        management.managers.retain(|bound| bound.manager.is_alive());
        for bound in &mut management.managers {
            bound.heads.retain(|advertised| {
                let present = management.advertised_states.iter().any(|(output, _)| *output == advertised.output);
                if !present {
                    finish_head(advertised);
                }
                present
            });
            for (output, state) in &management.advertised_states {
                if let Some(advertised) = bound.heads.iter_mut().find(|advertised| advertised.output == *output) {
                    send_head_changes(&dh, advertised, state);
                } else if let Some(advertised) = advertise_head(&dh, &bound.manager, output, state) {
                    bound.heads.push(advertised);
                }
            }
            bound.manager.done(management.serial);
        }
    }
}
