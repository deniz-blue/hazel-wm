use smithay::{
    backend::input::{Axis, AxisSource},
    output::WeakOutput,
};

use crate::core::input::scroll::Scroll;

const V120_PER_STEP: f64 = 120.0;

#[derive(Default)]
pub struct VirtualPointer {
    pub named_output: Option<WeakOutput>,
    pub held_buttons: Vec<u32>,
    pub scroll_frame: ScrollFrame,
}

impl VirtualPointer {
    pub fn change_button(&mut self, button: u32, pressed: bool) -> bool {
        let held_at = self.held_buttons.iter().position(|&held| held == button);
        match (pressed, held_at) {
            (true, None) => self.held_buttons.push(button),
            (false, Some(index)) => {
                self.held_buttons.remove(index);
            }
            _ => return false,
        }
        true
    }
}

#[derive(Clone, Copy, Default)]
struct ScrolledAxis {
    pixels: Option<f64>,
    v120: Option<f64>,
}

#[derive(Default)]
pub struct ScrollFrame {
    source: Option<AxisSource>,
    horizontal: ScrolledAxis,
    vertical: ScrolledAxis,
}

impl ScrollFrame {
    pub fn set_source(&mut self, source: AxisSource) {
        self.source = Some(source);
    }

    fn axis_mut(&mut self, axis: Axis) -> &mut ScrolledAxis {
        match axis {
            Axis::Horizontal => &mut self.horizontal,
            Axis::Vertical => &mut self.vertical,
        }
    }

    pub fn add_pixels(&mut self, axis: Axis, pixels: f64) {
        *self.axis_mut(axis).pixels.get_or_insert_default() += pixels;
    }

    pub fn add_steps(&mut self, axis: Axis, steps: i32) {
        *self.axis_mut(axis).v120.get_or_insert_default() += f64::from(steps) * V120_PER_STEP;
    }

    pub fn finish(&mut self) -> Option<Scroll> {
        let frame = std::mem::take(self);
        let scrolled = frame.horizontal.pixels.is_some() || frame.vertical.pixels.is_some();
        scrolled.then(|| Scroll {
            source: frame.source.unwrap_or(AxisSource::Wheel),
            horizontal: frame.horizontal.pixels,
            vertical: frame.vertical.pixels,
            horizontal_v120: frame.horizontal.v120,
            vertical_v120: frame.vertical.v120,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_adds_up_what_came_before_it_and_starts_over() {
        let mut frame = ScrollFrame::default();
        frame.add_pixels(Axis::Vertical, 15.0);
        frame.add_steps(Axis::Vertical, 1);
        frame.add_pixels(Axis::Vertical, 15.0);
        frame.add_steps(Axis::Vertical, 1);
        let scroll = frame.finish().unwrap();
        assert_eq!((scroll.vertical, scroll.vertical_v120, scroll.horizontal), (Some(30.0), Some(240.0), None));
        assert!(frame.finish().is_none());
    }

    #[test]
    fn a_button_is_pressed_and_released_once() {
        let mut pointer = VirtualPointer::default();
        assert!(!pointer.change_button(272, false));
        assert!(pointer.change_button(272, true));
        assert!(!pointer.change_button(272, true));
        assert!(pointer.change_button(272, false));
    }
}
