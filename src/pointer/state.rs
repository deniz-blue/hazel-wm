use std::sync::atomic::{AtomicU64, Ordering};

use smithay::{
    input::pointer::CursorImageStatus,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point, Serial},
};

use crate::{
    animation::property::AnimatedProperty,
    drawing::store::SharedDrawable,
    pointer::{
        absolute::PointerAbsoluteMapping,
        cursor::{images::CursorSettings, surfaces::DragIcon},
        gestures::ActiveGesture,
    },
    window::drag::WindowDrag,
};

pub struct PointerState {
    pub pressed_buttons: Vec<u32>,
    pub absolute_mapping: PointerAbsoluteMapping,
    pub previous_absolute_position: Point<f64, Logical>,
    pub app_cursor_image: CursorImageStatus,
    pub app_hid_cursor_at_enter: Option<Serial>,
    pub reported_app_cursor: CursorImageStatus,
    pub drag_icon: Option<DragIcon>,
    pub cursor: CursorSettings,
    pub gesture: Option<ActiveGesture>,
    pub window_drag: Option<WindowDrag>,
    pub position: AnimatedProperty,
    pub hovered: Vec<SharedDrawable>,
    pub pressed_on: Vec<SharedDrawable>,
    pub surfaces_with_constraints_left_to_config: Vec<WlSurface>,
    pub id: u64,
}

impl Default for PointerState {
    fn default() -> Self {
        Self::new()
    }
}

impl PointerState {
    pub fn new() -> Self {
        Self {
            pressed_buttons: vec![],
            absolute_mapping: PointerAbsoluteMapping::FirstContainingOutput,
            previous_absolute_position: (0.0, 0.0).into(),
            app_cursor_image: CursorImageStatus::default_named(),
            app_hid_cursor_at_enter: None,
            reported_app_cursor: CursorImageStatus::default_named(),
            drag_icon: None,
            cursor: CursorSettings::default(),
            gesture: None,
            window_drag: None,
            position: AnimatedProperty::default(),
            hovered: vec![],
            pressed_on: vec![],
            surfaces_with_constraints_left_to_config: vec![],
            id: {
                static NEXT: AtomicU64 = AtomicU64::new(1);
                NEXT.fetch_add(1, Ordering::Relaxed)
            },
        }
    }
}
