use std::{
    cell::{Cell, RefCell},
    time::Duration,
};

use smithay::{
    input::pointer::{MotionEvent, PointerHandle},
    output::Output,
    utils::{Logical, Point, Rectangle, SERIAL_COUNTER},
};

use crate::core::{
    Hazel,
    animation::{animated::Animated, property::AnimatedProperty, value::Value},
    compositor::HazelCompositor,
    outputs::is_output_ignored,
};

#[derive(Default)]
struct OutputPositionAnimation {
    position: RefCell<AnimatedProperty>,
    last_drawn_location: Cell<Option<Point<i32, Logical>>>,
}

fn output_position_animation(output: &Output) -> &OutputPositionAnimation {
    output.user_data().insert_if_missing(OutputPositionAnimation::default);
    output.user_data().get::<OutputPositionAnimation>().expect("inserted above")
}

pub fn output_position_animation_of(output: &Output) -> Option<Animated> {
    output_position_animation(output).position.borrow().animation()
}

impl HazelCompositor {
    pub fn drawn_output_location(&self, output: &Output) -> Point<i32, Logical> {
        let resting = Value::point(output.current_location().to_f64());
        output_position_animation(output).position.borrow().drawn(self.frame_clock.now_ms(), resting).as_point().to_i32_round()
    }

    pub fn drawn_output_area(&self, output: &Output) -> Option<Rectangle<i32, Logical>> {
        self.space.output_geometry(output).map(|area| Rectangle::new(self.drawn_output_location(output), area.size))
    }

    fn pointer_slides(&self) -> Vec<(PointerHandle<Hazel>, Point<f64, Logical>)> {
        let mut slides = Vec::new();
        for output in self.space.outputs() {
            let drawn = self.drawn_output_location(output);
            let Some(before) = output_position_animation(output).last_drawn_location.replace(Some(drawn)) else { continue };
            let Some(area) = self.space.output_geometry(output).filter(|_| before != drawn) else { continue };
            let area_before = Rectangle::new(before, area.size).to_f64();
            let pointers = self.seats.values().filter_map(smithay::input::Seat::get_pointer);
            slides.extend(pointers.filter(|pointer| area_before.contains(pointer.current_location())).map(|pointer| (pointer, (drawn - before).to_f64())));
        }
        slides
    }
}

impl Hazel {
    pub fn set_output_position(&mut self, output: &Output, position: Point<i32, Logical>) {
        let animation = output_position_animation(output);
        animation.position.borrow_mut().clear();
        animation.last_drawn_location.set(Some(position));
        self.place_output(output, position);
    }

    pub fn animate_output_position(&mut self, output: &Output, position: Animated) {
        let target = position.target().as_point().to_i32_round();
        if position.is_fixed() {
            self.set_output_position(output, target);
            return;
        }
        let resting = Value::point(output.current_location().to_f64());
        output_position_animation(output).position.borrow_mut().assign(position, resting, self.compositor.frame_clock.now_ms());
        self.place_output(output, target);
    }

    fn place_output(&mut self, output: &Output, position: Point<i32, Logical>) {
        output.change_current_state(None, None, None, Some(position));
        if !is_output_ignored(output) {
            self.compositor.space.map_output(output, position);
        }
        self.output_geometry_changed(output);
    }

    pub fn slide_pointers_with_their_outputs(&mut self) {
        for (pointer, delta) in self.compositor.pointer_slides() {
            let location = pointer.current_location() + delta;
            let under = self.compositor.input_under(location);
            let time = Duration::from(self.compositor.presentation_clock.now()).as_millis() as u32;
            pointer.motion(self, under, &MotionEvent { location, serial: SERIAL_COUNTER.next_serial(), time });
            pointer.frame(self);
        }
    }
}
