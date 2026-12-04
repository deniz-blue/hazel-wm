use std::cell::{Cell, RefCell};

use smithay::{
    input::{Seat, pointer::PointerHandle},
    output::Output,
    utils::{Logical, Point, Rectangle},
};

use crate::core::{
    Hazel,
    animation::{animated::Animated, property::AnimatedProperty, value::Value},
    compositor::HazelCompositor,
    output::is_output_ignored,
};

#[derive(Default)]
struct OutputPositionAnimation {
    position: RefCell<AnimatedProperty>,
    last_drawn_location: Cell<Option<Point<i32, Logical>>>,
}

fn output_position_animation(output: &Output) -> &OutputPositionAnimation {
    output.user_data().get_or_insert(OutputPositionAnimation::default)
}

pub fn output_position_animation_of(output: &Output) -> Option<Animated> {
    output_position_animation(output).position.borrow().animation()
}

impl HazelCompositor {
    fn drawn_output_location(&self, output: &Output) -> Point<i32, Logical> {
        let resting = Value::point(output.current_location().to_f64());
        output_position_animation(output).position.borrow().drawn(self.frame_clock.now_ms(), resting).as_point().to_i32_round()
    }

    pub fn drawn_output_area(&self, output: &Output) -> Option<Rectangle<i32, Logical>> {
        self.space.output_geometry(output).map(|area| Rectangle::new(self.drawn_output_location(output), area.size))
    }

    pub fn area_around_all_outputs(&self) -> Option<Rectangle<i32, Logical>> {
        self.space.outputs().filter_map(|output| self.drawn_output_area(output)).reduce(Rectangle::merge)
    }

    fn pointers_on_outputs_that_slid(&self) -> Vec<PointerHandle<Hazel>> {
        let mut on_slid_outputs = vec![];
        for output in self.space.outputs() {
            let drawn = self.drawn_output_location(output);
            let Some(before) = output_position_animation(output).last_drawn_location.replace(Some(drawn)) else { continue };
            let Some(area) = self.space.output_geometry(output).filter(|_| before != drawn) else { continue };
            let areas = [before, drawn].map(|location| Rectangle::new(location, area.size).to_f64());
            let pointers = self.seats.values().filter_map(Seat::get_pointer);
            on_slid_outputs.extend(pointers.filter(|pointer| areas.iter().any(|area| area.contains(pointer.current_location()))));
        }
        on_slid_outputs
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

    pub fn refocus_pointers_on_outputs_that_slid(&mut self) {
        for pointer in self.compositor.pointers_on_outputs_that_slid() {
            self.focus_pointer_on_what_is_at(&pointer, pointer.current_location());
        }
    }
}
