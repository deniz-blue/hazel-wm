use std::error::Error as StdError;

use smithay::{
    backend::input::{AbsolutePositionEvent, Device, Event, InputBackend},
    input::pointer::PointerHandle,
    output::Output,
    utils::{Logical, Rectangle, SERIAL_COUNTER},
};

use crate::{
    compositor::{Hazel, state::HazelCompositor},
    output::view::OutputView,
    pointer::lua::PointerMoveEvent,
};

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

impl Hazel {
    pub fn on_pointer_absolute<B: InputBackend>(&mut self, event: &B::PointerMotionAbsoluteEvent) -> std::result::Result<(), Box<dyn StdError>> {
        let device_id = event.device().id();
        let Some((_, pointer_handle)) = self.compositor.get_pointer_handle(&device_id) else {
            return Ok(());
        };

        let previous_output_position =
            self.compositor.pointers.get(&pointer_handle).map_or_else(|| pointer_handle.current_location(), |s| s.previous_absolute_position);

        let Some(view) = self.compositor.view_mapped_by_absolute_pointer(&pointer_handle) else {
            return Ok(());
        };

        let serial = SERIAL_COUNTER.next_serial();
        let location_output = event.position_transformed(view.screen_size);
        let location = view.canvas_point_at(location_output);
        let utime = event.time();

        let delta = location_output - previous_output_position;

        self.compositor.pointers.entry(pointer_handle.clone()).or_default().previous_absolute_position = location_output;

        self.send_pointer_motion(PointerMoveEvent {
            common: self.compositor.pointer_event_common(&pointer_handle, Some(device_id)),
            pointer: pointer_handle.clone(),
            delta,
            delta_unaccel: delta,
            output_position: Some(location_output),
            position: location,
            serial,
            utime,
        })
    }
}
