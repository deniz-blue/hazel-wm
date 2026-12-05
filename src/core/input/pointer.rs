use std::sync::atomic::{AtomicU64, Ordering};

use smithay::{
    input::pointer::{CursorImageStatus, PointerHandle},
    output::Output,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point, Rectangle},
};

use crate::{
    core::{
        Hazel,
        compositor::HazelCompositor,
        input::{cursor::CursorSettings, gestures::ActiveGesture, pointer_surfaces::DragIcon},
        window::drag::WindowDrag,
    },
    output::view::OutputView,
};

pub struct PointerState {
    pub pressed_buttons: Vec<u32>,
    pub absolute_mapping: PointerAbsoluteMapping,
    pub previous_absolute_position: Point<f64, Logical>,
    pub app_cursor_image: CursorImageStatus,
    pub drag_icon: Option<DragIcon>,
    pub cursor: CursorSettings,
    pub gesture: Option<ActiveGesture>,
    pub window_drag: Option<WindowDrag>,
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
            drag_icon: None,
            cursor: CursorSettings::default(),
            gesture: None,
            window_drag: None,
            surfaces_with_constraints_left_to_config: vec![],
            id: {
                static NEXT: AtomicU64 = AtomicU64::new(1);
                NEXT.fetch_add(1, Ordering::Relaxed)
            },
        }
    }
}

pub enum PointerAbsoluteMapping {
    FirstContainingOutput,
    Output(Output),
    Space(Rectangle<i32, Logical>),
}

impl HazelCompositor {
    pub fn view_mapped_by_absolute_pointer(&self, pointer: &PointerHandle<Hazel>) -> Option<OutputView> {
        let mapping = self.pointers.get(pointer).map_or(&PointerAbsoluteMapping::FirstContainingOutput, |state| &state.absolute_mapping);
        match mapping {
            PointerAbsoluteMapping::FirstContainingOutput => {
                let containing = self.outputs_whose_area_contains(pointer.current_location()).first().copied();
                self.drawn_view_of(containing.or_else(|| self.space.outputs().next())?)
            }
            PointerAbsoluteMapping::Output(output) => self.drawn_view_of(output),
            PointerAbsoluteMapping::Space(rect) => Some(OutputView::new(rect.to_f64(), rect.size)),
        }
    }
}
