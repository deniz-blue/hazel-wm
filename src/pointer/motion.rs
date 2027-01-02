use std::error::Error as StdError;

use smithay::{
    backend::input::{Device, Event, InputBackend, InputTime, PointerMotionEvent},
    input::pointer::PointerHandle,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point, SERIAL_COUNTER},
};

use crate::{
    compositor::{Hazel, state::HazelCompositor},
    lua::conversions::LuaErrorExt,
    pointer::{
        constraints::{ConstraintEffect, clamp_to},
        lua::PointerMoveEvent,
    },
};

impl Hazel {
    pub fn on_pointer_motion<B: InputBackend>(&mut self, event: &B::PointerMotionEvent) -> std::result::Result<(), Box<dyn StdError>> {
        let device_id = event.device().id();
        let Some((_, pointer)) = self.compositor.get_pointer_handle(&device_id) else {
            return Ok(());
        };

        self.move_pointer_by(&pointer, Some(device_id), event.delta(), event.delta_unaccel(), event.time())
    }

    pub fn move_pointer_by(
        &mut self,
        pointer: &PointerHandle<Self>,
        device: Option<String>,
        delta: Point<f64, Logical>,
        delta_unaccel: Point<f64, Logical>,
        time: InputTime,
    ) -> std::result::Result<(), Box<dyn StdError>> {
        let zoom = self.compositor.drawn_view_showing(pointer.current_location()).map_or(1.0, |view| view.zoom());
        self.send_pointer_motion(PointerMoveEvent {
            common: self.compositor.pointer_event_common(pointer, device),
            pointer: pointer.clone(),
            serial: SERIAL_COUNTER.next_serial(),
            time,
            delta,
            delta_unaccel,
            output_position: None,
            position: pointer.current_location() + delta.downscale(zoom),
        })
    }

    pub fn move_pointer(
        &mut self,
        pointer: &PointerHandle<Self>,
        position: Point<f64, Logical>,
        time: InputTime,
    ) -> std::result::Result<(), Box<dyn StdError>> {
        self.compositor.pointers.entry(pointer.clone()).or_default().previous_absolute_position = position;
        self.move_pointer_to(pointer, None, position, None, time)
    }

    pub fn move_pointer_to(
        &mut self,
        pointer: &PointerHandle<Self>,
        device: Option<String>,
        position: Point<f64, Logical>,
        output_position: Option<Point<f64, Logical>>,
        time: InputTime,
    ) -> std::result::Result<(), Box<dyn StdError>> {
        let event = self.compositor.pointer_move_event(pointer, device, position, output_position, time);
        self.send_pointer_motion(event)
    }

    pub fn send_pointer_motion(&mut self, event: PointerMoveEvent) -> std::result::Result<(), Box<dyn StdError>> {
        self.compositor.pointers.entry(event.pointer.clone()).or_default().position.clear();
        self.deliver_pointer_motion(event)
    }

    pub(super) fn deliver_pointer_motion(&mut self, mut event: PointerMoveEvent) -> std::result::Result<(), Box<dyn StdError>> {
        self.notify_idle_activity();
        let pointer = event.pointer.clone();
        let held = self.compositor.input_under(pointer.current_location());
        let effect = self.constraint_effect(&pointer, held.as_ref());
        let locked = matches!(effect, ConstraintEffect::Locked);
        match &effect {
            ConstraintEffect::Locked => event.position = pointer.current_location(),
            ConstraintEffect::ConfinedTo(bounds) => event.position = clamp_to(*bounds, event.position),
            ConstraintEffect::Free => {}
        }
        self.update_drawable_hover(&pointer, event.position, &event)?;
        let over = self.compositor.drawables_under(event.position);
        let captured = self.compositor.pointers.entry(pointer.clone()).or_default().pressed_on.clone();
        let targets: Vec<_> =
            captured.iter().chain(over.iter().filter(|drawable| !captured.iter().any(|held| std::rc::Rc::ptr_eq(held, drawable)))).cloned().collect();
        Self::deliver_to_drawables(PointerMoveEvent::EVENT_NAME, &targets, &event, &event.common.default_action)?;
        self.wm().input.events.emit(PointerMoveEvent::EVENT_NAME, event.clone()).into_box()?;

        if !event.common.default_action.is_prevented() {
            self.forward_pointer_motion(&event, held, locked);
            self.continue_window_drag(&pointer, event.position);
        }
        Ok(())
    }

    fn forward_pointer_motion(&mut self, event: &PointerMoveEvent, held: Option<(WlSurface, Point<f64, Logical>)>, locked: bool) {
        let pointer = &event.pointer;
        if locked {
            pointer.relative_motion(self, held, &event.relative_motion());
            pointer.frame(self);
            return;
        }
        let under = self.compositor.input_under(event.position);
        pointer.motion(self, under.clone(), &event.motion());
        pointer.relative_motion(self, under, &event.relative_motion());
        pointer.frame(self);
    }
}

impl HazelCompositor {
    pub(super) fn pointer_move_event(
        &self,
        pointer: &PointerHandle<Hazel>,
        device: Option<String>,
        position: Point<f64, Logical>,
        output_position: Option<Point<f64, Logical>>,
        time: InputTime,
    ) -> PointerMoveEvent {
        let delta = position - pointer.current_location();
        PointerMoveEvent {
            common: self.pointer_event_common(pointer, device),
            pointer: pointer.clone(),
            serial: SERIAL_COUNTER.next_serial(),
            time,
            delta,
            delta_unaccel: delta,
            output_position,
            position,
        }
    }
}
