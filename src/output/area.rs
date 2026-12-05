use std::cell::{Cell, RefCell};

use smithay::{
    output::{Mode, Output},
    utils::{Logical, Point, Rectangle, Size, Transform},
};

use crate::{
    animation::{animated::Animated, property::AnimatedProperty, value::Value},
    compositor::Hazel,
    output::is_output_ignored,
};

const ASPECT_ROUNDING_ERROR: f64 = 1e-6;

#[derive(Clone, Copy, PartialEq)]
struct ScreenSetup {
    mode: Option<Mode>,
    transform: Transform,
    scale: f64,
}

impl ScreenSetup {
    fn of(output: &Output) -> Self {
        Self { mode: output.current_mode(), transform: output.current_transform(), scale: output.current_scale().fractional_scale() }
    }
}

#[derive(Clone, Copy)]
struct AssignedSize {
    size: Size<f64, Logical>,
    made_for: ScreenSetup,
}

#[derive(Default)]
pub(super) struct OutputAreaState {
    pub(super) animation: RefCell<AnimatedProperty>,
    assigned_size: Cell<Option<AssignedSize>>,
    pub(super) last_drawn: Cell<Option<Rectangle<f64, Logical>>>,
}

pub(super) fn area_state(output: &Output) -> &OutputAreaState {
    output.user_data().get_or_insert(OutputAreaState::default)
}

pub fn logical_output_size(output: &Output) -> Option<Size<i32, Logical>> {
    let mode = output.current_mode()?;
    let turned = output.current_transform().transform_size(mode.size);
    Some(turned.to_f64().to_logical(output.current_scale().fractional_scale()).to_i32_ceil())
}

pub(super) fn target_area_at(output: &Output, corner: Point<i32, Logical>) -> Option<Rectangle<f64, Logical>> {
    let assigned = area_state(output).assigned_size.get().map(|assigned| assigned.size);
    let size = assigned.or_else(|| logical_output_size(output).map(Size::to_f64))?;
    Some(Rectangle::new(corner.to_f64(), size))
}

pub fn output_area_animation(output: &Output) -> Option<Animated> {
    let resting = target_area_at(output, output.current_location())?;
    let animation = area_state(output).animation.borrow().animation();
    Some(animation.unwrap_or_else(|| Animated::fixed(Value::rect(resting))))
}

fn check_area_aspect(area: Size<f64, Logical>, screen: Size<i32, Logical>) -> Result<(), String> {
    let stretch = (area.w / area.h) / (f64::from(screen.w) / f64::from(screen.h));
    if area.w > 0.0 && area.h > 0.0 && (stretch - 1.0).abs() <= ASPECT_ROUNDING_ERROR {
        return Ok(());
    }
    Err(format!("an output's area keeps the aspect ratio of its size, {}x{}, got {}x{}", screen.w, screen.h, area.w, area.h))
}

pub(super) fn reset_area_size_if_screen_changed(output: &Output) {
    let state = area_state(output);
    if state.assigned_size.get().is_some_and(|assigned| assigned.made_for != ScreenSetup::of(output)) {
        state.assigned_size.set(None);
        state.animation.borrow_mut().clear();
        state.last_drawn.set(None);
    }
}

impl Hazel {
    pub fn set_output_corner(&mut self, output: &Output, corner: Point<i32, Logical>) {
        let state = area_state(output);
        state.animation.borrow_mut().clear();
        state.last_drawn.set(None);
        self.place_output(output, corner);
    }

    pub fn assign_output_area(&mut self, output: &Output, area: Animated) -> Result<(), String> {
        let target = area.target().as_rect();
        let screen = logical_output_size(output).ok_or_else(|| format!("{} has no mode", output.name()))?;
        check_area_aspect(target.size, screen)?;
        let corner = target.loc.to_i32_round();
        let resting = target_area_at(output, output.current_location()).unwrap_or(target);
        let state = area_state(output);
        state.assigned_size.set(Some(AssignedSize { size: target.size, made_for: ScreenSetup::of(output) }));
        if area.is_fixed() {
            self.set_output_corner(output, corner);
        } else {
            state.animation.borrow_mut().assign(area, Value::rect(resting), self.compositor.frame_clock.now_ms());
            self.place_output(output, corner);
        }
        Ok(())
    }

    fn place_output(&mut self, output: &Output, corner: Point<i32, Logical>) {
        output.change_current_state(None, None, None, Some(corner));
        if !is_output_ignored(output) {
            self.compositor.space.map_output(output, corner);
        }
        self.output_geometry_changed(output);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_area_may_differ_from_the_screen_in_size_but_not_in_aspect() {
        let screen = Size::from((1707, 960));
        assert!(check_area_aspect((1707.0, 960.0).into(), screen).is_ok());
        assert!(check_area_aspect((1707.0 / 0.3, 960.0 / 0.3).into(), screen).is_ok());
        for wrong in [(1707.0, 961.0), (0.0, 0.0), (-1707.0, -960.0), (f64::NAN, 960.0)] {
            assert!(check_area_aspect(wrong.into(), screen).is_err(), "{wrong:?}");
        }
    }
}
