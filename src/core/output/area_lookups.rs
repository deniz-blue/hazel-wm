use smithay::{
    desktop::Window,
    input::{Seat, pointer::PointerHandle},
    output::Output,
    utils::{Logical, Point, Rectangle},
};

use crate::{
    animation::value::Value,
    core::{
        Hazel,
        compositor::HazelCompositor,
        output::{
            area::{area_state, target_area_at},
            view::OutputView,
        },
    },
};

impl HazelCompositor {
    pub fn target_view_of(&self, output: &Output) -> Option<OutputView> {
        let unzoomed = self.space.output_geometry(output)?;
        Some(OutputView::new(target_area_at(output, unzoomed.loc)?, unzoomed.size))
    }

    pub fn drawn_view_of(&self, output: &Output) -> Option<OutputView> {
        let target = self.target_view_of(output)?;
        let drawn = area_state(output).animation.borrow().drawn(self.frame_clock.now_ms(), Value::rect(target.area));
        Some(OutputView::new(drawn.as_rect(), target.screen_size))
    }

    pub fn drawn_view_showing(&self, canvas_point: Point<f64, Logical>) -> Option<OutputView> {
        let views = self.space.outputs().filter_map(|output| self.drawn_view_of(output));
        views.filter(|view| view.area.contains(canvas_point)).last()
    }

    pub fn outputs_whose_area_contains(&self, canvas_point: Point<f64, Logical>) -> Vec<&Output> {
        let contains = |output: &&Output| self.target_view_of(output).is_some_and(|view| view.area.contains(canvas_point));
        let mut outputs: Vec<_> = self.space.outputs().filter(contains).collect();
        outputs.reverse();
        outputs
    }

    pub fn area_around_all_outputs(&self) -> Option<Rectangle<f64, Logical>> {
        self.space.outputs().filter_map(|output| Some(self.drawn_view_of(output)?.area)).reduce(Rectangle::merge)
    }

    fn area_around_drawn_and_target(&self, output: &Output) -> Option<Rectangle<f64, Logical>> {
        Some(self.drawn_view_of(output)?.area.merge(self.target_view_of(output)?.area))
    }

    pub fn does_output_pace_window(&self, output: &Output, window: &Window) -> bool {
        let Some(bounds) = self.space.element_bbox(window) else { return true };
        let reaches = |output: &Output| self.area_around_drawn_and_target(output).is_some_and(|area| area.overlaps(bounds.to_f64()));
        reaches(output) || !self.space.outputs().any(reaches)
    }

    fn pointers_on_outputs_that_slid(&self) -> Vec<PointerHandle<Hazel>> {
        let mut on_slid_outputs = vec![];
        for output in self.space.outputs() {
            let Some(drawn) = self.drawn_view_of(output).map(|view| view.area) else { continue };
            let Some(before) = area_state(output).last_drawn.replace(Some(drawn)).filter(|before| *before != drawn) else { continue };
            let pointers = self.seats.values().filter_map(Seat::get_pointer);
            on_slid_outputs.extend(pointers.filter(|pointer| [before, drawn].iter().any(|area| area.contains(pointer.current_location()))));
        }
        on_slid_outputs
    }
}

impl Hazel {
    pub fn refocus_pointers_on_outputs_that_slid(&mut self) {
        for pointer in self.compositor.pointers_on_outputs_that_slid() {
            self.focus_pointer_on_what_is_at(&pointer, pointer.current_location());
        }
    }
}
