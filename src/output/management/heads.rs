use smithay::{
    output::{Mode, Output, WeakOutput},
    reexports::{
        wayland_protocols_wlr::output_management::v1::server::{
            zwlr_output_head_v1::ZwlrOutputHeadV1, zwlr_output_manager_v1::ZwlrOutputManagerV1, zwlr_output_mode_v1::ZwlrOutputModeV1,
        },
        wayland_server::{Client, DisplayHandle, Resource},
    },
    utils::{Logical, Point, Size, Transform},
};

use crate::{compositor::Hazel, output::is_output_ignored};

const HEAD_DETAILS_SINCE: u32 = 2;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct HeadState {
    pub(super) name: String,
    pub(super) description: String,
    pub(super) physical_size: Size<i32, smithay::utils::Raw>,
    pub(super) make: String,
    pub(super) model: String,
    pub(super) serial_number: String,
    pub(super) modes: Vec<Mode>,
    pub(super) preferred_mode: Option<Mode>,
    pub(super) enabled: bool,
    pub(super) current_mode: Option<Mode>,
    pub(super) position: Point<i32, Logical>,
    pub(super) transform: Transform,
    pub(super) scale: f64,
}

impl HeadState {
    pub(super) fn of(output: &Output) -> Self {
        let properties = output.physical_properties();
        let current_mode = output.current_mode();
        let mut modes = output.modes();
        if let Some(current) = current_mode
            && !modes.contains(&current)
        {
            modes.push(current);
        }
        Self {
            name: output.name(),
            description: output.description(),
            physical_size: properties.size,
            make: properties.make,
            model: properties.model,
            serial_number: properties.serial_number,
            modes,
            preferred_mode: output.preferred_mode(),
            enabled: !is_output_ignored(output),
            current_mode,
            position: output.current_location(),
            transform: output.current_transform(),
            scale: output.current_scale().fractional_scale(),
        }
    }
}

pub(super) struct AdvertisedHead {
    pub(super) output: Output,
    pub(super) head: ZwlrOutputHeadV1,
    pub(super) modes: Vec<(Mode, ZwlrOutputModeV1)>,
    pub(super) sent: HeadState,
}

pub(super) fn advertise_head(dh: &DisplayHandle, manager: &ZwlrOutputManagerV1, output: &Output, state: &HeadState) -> Option<AdvertisedHead> {
    let client = manager.client()?;
    let head = client.create_resource::<ZwlrOutputHeadV1, WeakOutput, Hazel>(dh, manager.version(), output.downgrade()).ok()?;
    manager.head(&head);
    head.name(state.name.clone());
    head.description(state.description.clone());
    if state.physical_size.w > 0 && state.physical_size.h > 0 {
        head.physical_size(state.physical_size.w, state.physical_size.h);
    }
    if head.version() >= HEAD_DETAILS_SINCE {
        head.make(state.make.clone());
        head.model(state.model.clone());
        head.serial_number(state.serial_number.clone());
    }
    let mut advertised = AdvertisedHead { output: output.clone(), head, modes: vec![], sent: state.clone() };
    advertise_new_modes(dh, &client, &mut advertised, state);
    send_placement(&advertised, state);
    Some(advertised)
}

fn advertise_new_modes(dh: &DisplayHandle, client: &Client, advertised: &mut AdvertisedHead, state: &HeadState) {
    for mode in &state.modes {
        if advertised.modes.iter().any(|(known, _)| known == mode) {
            continue;
        }
        let Ok(resource) = client.create_resource::<ZwlrOutputModeV1, Mode, Hazel>(dh, advertised.head.version(), *mode) else {
            continue;
        };
        advertised.head.mode(&resource);
        resource.size(mode.size.w, mode.size.h);
        if mode.refresh > 0 {
            resource.refresh(mode.refresh);
        }
        if state.preferred_mode == Some(*mode) {
            resource.preferred();
        }
        advertised.modes.push((*mode, resource));
    }
}

fn send_placement(advertised: &AdvertisedHead, state: &HeadState) {
    let head = &advertised.head;
    head.enabled(i32::from(state.enabled));
    if !state.enabled {
        return;
    }
    if let Some(current) = state.current_mode.and_then(|mode| advertised.modes.iter().find(|(known, _)| *known == mode)) {
        head.current_mode(&current.1);
    }
    head.position(state.position.x, state.position.y);
    head.transform(state.transform.into());
    head.scale(state.scale);
}

pub(super) fn send_head_changes(dh: &DisplayHandle, advertised: &mut AdvertisedHead, state: &HeadState) {
    if advertised.sent == *state {
        return;
    }
    let Some(client) = advertised.head.client() else { return };
    if advertised.sent.description != state.description {
        advertised.head.description(state.description.clone());
    }
    advertised.modes.retain(|(mode, resource)| {
        let kept = state.modes.contains(mode);
        if !kept {
            resource.finished();
        }
        kept
    });
    advertise_new_modes(dh, &client, advertised, state);
    send_placement(advertised, state);
    advertised.sent = state.clone();
}

pub(super) fn finish_head(advertised: &AdvertisedHead) {
    for (_, mode) in &advertised.modes {
        mode.finished();
    }
    advertised.head.finished();
}

#[cfg(test)]
mod tests {
    use smithay::output::{PhysicalProperties, Subpixel};

    use super::*;

    #[test]
    fn a_head_lists_its_current_mode_even_when_the_output_does_not() {
        let output = Output::new(
            "winit".to_owned(),
            PhysicalProperties {
                size: (0, 0).into(),
                subpixel: Subpixel::Unknown,
                make: "Smithay".to_owned(),
                model: "Winit".to_owned(),
                serial_number: String::new(),
            },
        );
        let listed = Mode { size: (800, 600).into(), refresh: 60_000 };
        let resized = Mode { size: (1024, 700).into(), refresh: 60_000 };
        output.add_mode(listed);
        output.change_current_state(Some(resized), None, None, Some((10, 20).into()));
        let state = HeadState::of(&output);
        assert_eq!(state.modes, [listed, resized]);
        assert_eq!(state.current_mode, Some(resized));
        assert_eq!(state.position, Point::from((10, 20)));
        assert!(state.enabled);
    }
}
