use std::error::Error as StdError;

use smithay::{
    input::pointer::PointerHandle,
    utils::{Logical, Point},
};
use tracing::error;

use crate::{
    animation::{animated::Animated, value::Value},
    compositor::{GlobalHazel, Hazel},
};

impl Hazel {
    pub fn assign_pointer_position(&mut self, pointer: &PointerHandle<Self>, position: Animated) -> Result<(), Box<dyn StdError>> {
        if position.is_fixed() {
            let utime = self.compositor.presentation_clock.now().as_micros();
            return self.move_pointer(pointer, position.target().as_point(), utime);
        }
        let now_ms = self.compositor.frame_clock.now_ms();
        let from = Value::point(pointer.current_location());
        self.compositor.pointers.entry(pointer.clone()).or_default().position.assign_from(position, from, now_ms);
        Ok(())
    }

    pub fn step_pointer_animations(&mut self) {
        GlobalHazel::execute(self, |hazel| {
            let now_ms = hazel.compositor.frame_clock.now_ms();
            let running: Vec<_> = hazel
                .compositor
                .pointers
                .iter()
                .filter_map(|(pointer, state)| Some((pointer.clone(), state.position.animation()?, state.position.assignments())))
                .collect();
            for (pointer, animation, assignments) in running {
                let position = animation.value_at(now_ms).as_point();
                if let Err(e) = hazel.advance_pointer_to(&pointer, position) {
                    error!("Could not move a pointer along its animation: {e}");
                }
                let Some(state) = hazel.compositor.pointers.get_mut(&pointer) else { continue };
                if state.position.assignments() == assignments && animation.settled(now_ms) {
                    state.position.clear();
                }
            }
        });
    }

    fn advance_pointer_to(&mut self, pointer: &PointerHandle<Self>, position: Point<f64, Logical>) -> Result<(), Box<dyn StdError>> {
        if position == pointer.current_location() {
            return Ok(());
        }
        let utime = self.compositor.presentation_clock.now().as_micros();
        self.compositor.pointers.entry(pointer.clone()).or_default().previous_absolute_position = position;
        let event = self.compositor.pointer_move_event(pointer, None, position, None, utime);
        self.deliver_pointer_motion(event)
    }
}
