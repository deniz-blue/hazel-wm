use std::sync::{Arc, Mutex};

use smithay::{
    output::{Mode, WeakOutput},
    reexports::{
        wayland_protocols_wlr::output_management::v1::server::{
            zwlr_output_configuration_head_v1::{self, ZwlrOutputConfigurationHeadV1},
            zwlr_output_head_v1,
        },
        wayland_server::{Client, DataInit, Dispatch, DisplayHandle, Resource, WEnum},
    },
    utils::{Logical, Physical, Point, Size, Transform},
};

use super::heads::HeadState;
use crate::{compositor::Hazel, locking::LockRecovering};

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct RequestedHeadChanges {
    pub(super) mode: Option<Mode>,
    pub(super) position: Option<Point<i32, Logical>>,
    pub(super) transform: Option<Transform>,
    pub(super) scale: Option<f64>,
    pub(super) adaptive_sync: Option<bool>,
}

pub(super) struct ConfigurationHeadData {
    pub(super) output: WeakOutput,
    pub(super) changes: Arc<Mutex<RequestedHeadChanges>>,
}

impl Dispatch<ZwlrOutputConfigurationHeadV1, ConfigurationHeadData> for Hazel {
    fn request(
        _: &mut Self,
        _: &Client,
        configuration_head: &ZwlrOutputConfigurationHeadV1,
        request: zwlr_output_configuration_head_v1::Request,
        data: &ConfigurationHeadData,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use zwlr_output_configuration_head_v1::{Error, Request};
        let mut changes = data.changes.lock_recovering();
        let already_set = match request {
            Request::SetMode { mode } => {
                let Some(mode) = mode.data::<Mode>().copied() else { return };
                if data.output.upgrade().is_none_or(|output| !HeadState::of(&output).modes.contains(&mode)) {
                    configuration_head.post_error(Error::InvalidMode, "the mode is not one of this head's");
                    return;
                }
                changes.mode.replace(mode).is_some()
            }
            Request::SetCustomMode { width, height, refresh } => {
                if width <= 0 || height <= 0 || refresh < 0 {
                    configuration_head.post_error(Error::InvalidCustomMode, format!("{width}x{height}@{refresh} is not a mode"));
                    return;
                }
                changes.mode.replace(Mode { size: Size::<i32, Physical>::from((width, height)), refresh }).is_some()
            }
            Request::SetPosition { x, y } => changes.position.replace(Point::from((x, y))).is_some(),
            Request::SetTransform { transform } => {
                let WEnum::Value(transform) = transform else {
                    configuration_head.post_error(Error::InvalidTransform, "unknown transform");
                    return;
                };
                changes.transform.replace(transform.into()).is_some()
            }
            Request::SetScale { scale } => {
                if scale <= 0.0 {
                    configuration_head.post_error(Error::InvalidScale, format!("scale {scale} is not above zero"));
                    return;
                }
                changes.scale.replace(scale).is_some()
            }
            Request::SetAdaptiveSync { state } => {
                let WEnum::Value(state) = state else {
                    configuration_head.post_error(Error::InvalidAdaptiveSyncState, "unknown adaptive sync state");
                    return;
                };
                changes.adaptive_sync.replace(state == zwlr_output_head_v1::AdaptiveSyncState::Enabled).is_some()
            }
            _ => false,
        };
        if already_set {
            configuration_head.post_error(Error::AlreadySet, "the property was already set");
        }
    }
}
