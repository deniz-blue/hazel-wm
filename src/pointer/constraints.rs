use smithay::{
    backend::renderer::utils::with_renderer_surface_state,
    input::{Seat, pointer::PointerHandle},
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{IsAlive, Logical, Point, Rectangle},
    wayland::{
        compositor::{RectangleKind, RegionAttributes},
        pointer_constraints::{PointerConstraint, PointerConstraintsHandler, with_pointer_constraint},
    },
};

use crate::{
    compositor::{Hazel, state::HazelCompositor},
    pointer::lua::constraints::PointerConstraint as LuaPointerConstraint,
};

#[derive(Debug, PartialEq)]
pub enum ConstraintEffect {
    Free,
    Locked,
    ConfinedTo(Rectangle<f64, Logical>),
}

fn region_bounds(region: &RegionAttributes) -> Option<Rectangle<i32, Logical>> {
    region.rects.iter().filter(|(kind, _)| matches!(kind, RectangleKind::Add)).map(|(_, rect)| *rect).reduce(smithay::utils::Rectangle::merge)
}

fn surface_bounds(surface: &WlSurface) -> Option<Rectangle<i32, Logical>> {
    with_renderer_surface_state(surface, |state| state.surface_size()).flatten().map(Rectangle::from_size)
}

const SMALLEST_STEP: f64 = 1.0 / 256.0;

// The far edge of a surface is outside it, so the last point inside is one wl_fixed step short.
pub fn clamp_to(rect: Rectangle<f64, Logical>, point: Point<f64, Logical>) -> Point<f64, Logical> {
    let max = rect.loc + Point::from((rect.size.w - SMALLEST_STEP, rect.size.h - SMALLEST_STEP));
    (point.x.clamp(rect.loc.x, max.x), point.y.clamp(rect.loc.y, max.y)).into()
}

enum ActiveConstraint {
    Locked,
    ConfinedWithin(Option<Rectangle<i32, Logical>>),
}

fn active_constraint(surface: &WlSurface, pointer: &PointerHandle<Hazel>) -> Option<ActiveConstraint> {
    with_pointer_constraint(surface, pointer, |constraint| {
        let constraint = constraint.filter(|constraint| constraint.is_active())?;
        Some(match &*constraint {
            PointerConstraint::Locked(_) => ActiveConstraint::Locked,
            PointerConstraint::Confined(_) => ActiveConstraint::ConfinedWithin(constraint.region().and_then(region_bounds)),
        })
    })
}

pub fn is_pointer_locked(pointer: &PointerHandle<Hazel>) -> bool {
    pointer.current_focus().is_some_and(|surface| matches!(active_constraint(&surface, pointer), Some(ActiveConstraint::Locked)))
}

impl HazelCompositor {
    pub fn leave_constraint_to_config(&mut self, surface: &WlSurface, pointer: &PointerHandle<Hazel>) {
        let surfaces = &mut self.pointers.entry(pointer.clone()).or_default().surfaces_with_constraints_left_to_config;
        if !surfaces.contains(surface) {
            surfaces.push(surface.clone());
        }
    }

    pub fn take_back_constraint_from_config(&mut self, surface: &WlSurface, pointer: &PointerHandle<Hazel>) {
        if let Some(state) = self.pointers.get_mut(pointer) {
            state.surfaces_with_constraints_left_to_config.retain(|left| left != surface && left.alive());
        }
    }

    fn is_constraint_left_to_config(&self, surface: &WlSurface, pointer: &PointerHandle<Hazel>) -> bool {
        self.pointers.get(pointer).is_some_and(|state| state.surfaces_with_constraints_left_to_config.contains(surface))
    }

    fn is_pointer_in_constraint_region(&self, surface: &WlSurface, pointer: &PointerHandle<Hazel>) -> bool {
        let location = pointer.current_location();
        let Some((_, origin)) = self.input_under(location).filter(|(under, _)| under == surface) else {
            return false;
        };
        let on_surface = (location - origin).to_i32_floor();
        with_pointer_constraint(surface, pointer, |constraint| {
            constraint.is_some_and(|constraint| constraint.region().is_none_or(|region| region.contains(on_surface)))
        })
    }

    fn constraint_due_to_switch(&self, seat: &Seat<Hazel>) -> Option<(WlSurface, PointerHandle<Hazel>)> {
        let pointer = seat.get_pointer()?;
        let surface = pointer.current_focus()?;
        let active = with_pointer_constraint(&surface, &pointer, |constraint| constraint.map(|constraint| constraint.is_active()))?;
        if self.is_constraint_left_to_config(&surface, &pointer) {
            return None;
        }
        let focused = self.has_keyboard_focus_on(seat, &surface);
        let due = if active { !focused } else { focused && self.is_pointer_in_constraint_region(&surface, &pointer) };
        due.then_some((surface, pointer))
    }
}

impl Hazel {
    pub fn switch_pointer_constraints_with_keyboard_focus(&mut self) {
        let due: Vec<_> = self.compositor.seats.values().filter_map(|seat| self.compositor.constraint_due_to_switch(seat)).collect();
        for (surface, pointer) in due {
            with_pointer_constraint(&surface, &pointer, |constraint| match constraint {
                Some(constraint) if constraint.is_active() => constraint.deactivate(self, &surface, &pointer),
                Some(constraint) => constraint.activate(),
                None => {}
            });
        }
    }

    pub fn constraint_effect(&self, pointer: &PointerHandle<Self>, held: Option<&(WlSurface, Point<f64, Logical>)>) -> ConstraintEffect {
        let Some((surface, origin)) = held else {
            return ConstraintEffect::Free;
        };
        match active_constraint(surface, pointer) {
            None => ConstraintEffect::Free,
            Some(ActiveConstraint::Locked) => ConstraintEffect::Locked,
            Some(ActiveConstraint::ConfinedWithin(region)) => match region.or_else(|| surface_bounds(surface)) {
                Some(bounds) => ConstraintEffect::ConfinedTo(Rectangle::new(bounds.loc.to_f64() + *origin, bounds.size.to_f64())),
                None => ConstraintEffect::Free,
            },
        }
    }
}

impl PointerConstraintsHandler for Hazel {
    fn new_constraint(&mut self, surface: &WlSurface, pointer: &PointerHandle<Self>) {
        self.compositor.take_back_constraint_from_config(surface, pointer);
        self.compositor.pointers.entry(pointer.clone()).or_default().forget_cursor_hidden_before_constraint(pointer, surface);
        let _ = self.wm().input.events.emit(LuaPointerConstraint::EVENT_NAME, LuaPointerConstraint { surface: surface.clone(), pointer: pointer.clone() });
    }

    fn cursor_position_hint(&mut self, _: &WlSurface, _: &PointerHandle<Self>, _: Point<f64, Logical>) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_keeps_points_inside() {
        let rect = Rectangle::<f64, Logical>::new((10.0, 20.0).into(), (100.0, 50.0).into());
        assert_eq!(clamp_to(rect, (50.0, 30.0).into()), (50.0, 30.0).into());
        assert_eq!(clamp_to(rect, (0.0, 90.0).into()), (10.0, 70.0 - SMALLEST_STEP).into());
        assert_eq!(clamp_to(rect, (500.0, -5.0).into()), (110.0 - SMALLEST_STEP, 20.0).into());
    }

    #[test]
    fn region_bounds_ignore_subtracted_rectangles() {
        let rect = |x, y, w, h| Rectangle::<i32, Logical>::new((x, y).into(), (w, h).into());
        let region = RegionAttributes {
            rects: vec![(RectangleKind::Add, rect(0, 0, 10, 10)), (RectangleKind::Add, rect(20, 0, 10, 10)), (RectangleKind::Subtract, rect(0, 0, 100, 100))],
        };
        assert_eq!(region_bounds(&region), Some(rect(0, 0, 30, 10)));
        assert_eq!(region_bounds(&RegionAttributes::default()), None);
    }
}
