use crate::lua::api::wm_input_events::PreventableDefault;
use std::error::Error as StdError;

use smithay::{
    backend::input::{
        AbsolutePositionEvent, Axis, ButtonState, Device, Event,
        InputBackend, PointerAxisEvent, PointerButtonEvent as SmithayPointerButtonEvent,
        PointerMotionEvent,
    },
    input::pointer::PointerHandle,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    wayland::shell::wlr_layer::KeyboardInteractivity,
    utils::{Logical, Point, SERIAL_COUNTER},
};

use crate::{
    core::{
        Hazel,
        focus::FocusTarget,
        input::{
            pointer::PointerAbsoluteMapping,
            pointer_constraints::{ConstraintEffect, clamp_to},
            scroll::Scroll,
        },
    },
    lua::{
        api::wm_input_pointer::{PointerButtonEvent, PointerMoveEvent, PointerScrollEvent},
        ext::LuaErrorExt,
    },
};

impl Hazel {
    pub fn on_pointer_button<B: InputBackend>(
        &mut self,
        event: &B::PointerButtonEvent,
    ) -> std::result::Result<(), Box<dyn StdError>> {
        let device_id = event.device().id();
        let Some((_, pointer)) = self.compositor.get_pointer_handle(&device_id) else {
            return Ok(());
        };

        self.press_pointer_button(&pointer, Some(device_id), event.button_code(), event.state(), event.time())
    }

    pub fn press_pointer_button(
        &mut self,
        pointer: &PointerHandle<Hazel>,
        device: Option<String>,
        button: u32,
        state: ButtonState,
        utime: u64,
    ) -> std::result::Result<(), Box<dyn StdError>> {
        self.notify_idle_activity();
        let serial = SERIAL_COUNTER.next_serial();

        let pressed = &mut self
            .compositor
            .pointers
            .entry(pointer.clone())
            .or_default()
            .pressed_buttons;

        if state == ButtonState::Pressed {
            pressed.push(button);
        } else {
            pressed.retain(|&b| b != button);
        }

        let event = PointerButtonEvent {
            device,
            button,
            state,
            serial,
            utime,
            pointer: pointer.clone(),
            modifiers: self.compositor.modifiers_of_pointer(pointer),
            default_action: PreventableDefault::default(),
        };

        self.wm()
            .input
            .events
            .emit(PointerButtonEvent::EVENT_NAME, event.clone())
            .into_box()?;

        if !event.default_action.is_prevented() {
            pointer.button(self, &event.button_event());
            pointer.frame(self);
            if state == ButtonState::Pressed {
                self.focus_clicked_target(pointer);
            }
        }
        if state == ButtonState::Released {
            self.end_window_drag_on_release(pointer);
        }

        Ok(())
    }

    fn focus_clicked_target(&mut self, pointer: &PointerHandle<Hazel>) {
        let Some(seat) = self.compositor.seat_of_pointer(pointer) else {
            return;
        };
        let Some(target) = self.compositor.target_under(pointer.current_location()) else {
            return;
        };
        if let FocusTarget::Layer(layer) = &target
            && layer.cached_state().keyboard_interactivity != KeyboardInteractivity::OnDemand
        {
            return;
        }
        self.set_keyboard_focus(&seat, Some(&target));
        if let FocusTarget::Window(window) = &target {
            self.compositor.raise_window(window);
        }
    }

    pub fn on_pointer_motion<B: InputBackend>(
        &mut self,
        event: &B::PointerMotionEvent,
    ) -> std::result::Result<(), Box<dyn StdError>> {
        let device_id = event.device().id();
        let Some((_, pointer)) = self.compositor.get_pointer_handle(&device_id) else {
            return Ok(());
        };

        let event = PointerMoveEvent {
            device: Some(device_id),
            default_action: PreventableDefault::default(),
            pointer: pointer.clone(),
            serial: SERIAL_COUNTER.next_serial(),
            modifiers: self.compositor.modifiers_of_pointer(&pointer),
            utime: event.time(),
            delta: event.delta(),
            delta_unaccel: event.delta_unaccel(),
            output_position: None,
            position: pointer.current_location() + event.delta(),
        };
        self.send_pointer_motion(event)
    }

    pub fn move_pointer(
        &mut self,
        pointer: &PointerHandle<Hazel>,
        position: Point<f64, Logical>,
        utime: u64,
    ) -> std::result::Result<(), Box<dyn StdError>> {
        let delta = position - pointer.current_location();
        self.compositor
            .pointers
            .entry(pointer.clone())
            .or_default()
            .previous_absolute_position = position;
        self.send_pointer_motion(PointerMoveEvent {
            device: None,
            default_action: PreventableDefault::default(),
            pointer: pointer.clone(),
            serial: SERIAL_COUNTER.next_serial(),
            modifiers: self.compositor.modifiers_of_pointer(pointer),
            utime,
            delta,
            delta_unaccel: delta,
            output_position: None,
            position,
        })
    }

    fn send_pointer_motion(
        &mut self,
        mut event: PointerMoveEvent,
    ) -> std::result::Result<(), Box<dyn StdError>> {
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
        self.wm()
            .input
            .events
            .emit(PointerMoveEvent::EVENT_NAME, event.clone())
            .into_box()?;

        if !event.default_action.is_prevented() {
            self.forward_pointer_motion(&event, held, locked);
            self.continue_window_drag(&pointer, event.position);
        }
        Ok(())
    }

    fn forward_pointer_motion(
        &mut self,
        event: &PointerMoveEvent,
        held: Option<(WlSurface, Point<f64, Logical>)>,
        locked: bool,
    ) {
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

    pub fn on_pointer_absolute<B: InputBackend>(
        &mut self,
        event: &B::PointerMotionAbsoluteEvent,
    ) -> std::result::Result<(), Box<dyn StdError>> {
        let device_id = event.device().id();
        let Some((_, pointer_handle)) = self.compositor.get_pointer_handle(&device_id) else {
            return Ok(());
        };

        let previous_output_position = self
            .compositor
            .pointers
            .get(&pointer_handle).map_or_else(|| pointer_handle.current_location(), |s| s.previous_absolute_position);

        let mapping = self
            .compositor
            .pointers
            .get(&pointer_handle)
            .map_or(&PointerAbsoluteMapping::FirstContainingOutput, |s| &s.absolute_mapping);

        let coordinate_space = match mapping {
            PointerAbsoluteMapping::FirstContainingOutput => self
                .compositor
                .space
                .output_under(pointer_handle.current_location())
                .next()
                .or_else(|| self.compositor.space.outputs().next())
                .and_then(|o| self.compositor.space.output_geometry(o))
                .unwrap_or_default(),

            PointerAbsoluteMapping::Output(output) => self
                .compositor
                .space
                .output_geometry(output)
                .unwrap_or_default(),

            PointerAbsoluteMapping::Space(rect) => *rect,
        };

        let serial = SERIAL_COUNTER.next_serial();
        let location_output = event.position_transformed(coordinate_space.size);
        let location = location_output + coordinate_space.loc.to_f64();
        let utime = event.time();

        let delta = location_output - previous_output_position;

        self.compositor
            .pointers
            .entry(pointer_handle.clone())
            .or_default()
            .previous_absolute_position = location_output;

        self.send_pointer_motion(PointerMoveEvent {
            device: Some(device_id),
            default_action: PreventableDefault::default(),
            pointer: pointer_handle.clone(),
            delta,
            delta_unaccel: delta,
            output_position: Some(location_output),
            position: location,
            serial,
            modifiers: self.compositor.modifiers_of_pointer(&pointer_handle),
            utime,
        })
    }

    pub fn on_pointer_axis<B: InputBackend>(
        &mut self,
        event: &B::PointerAxisEvent,
    ) -> std::result::Result<(), Box<dyn StdError>> {
        let device_id = event.device().id();

        let Some((_, pointer)) = self.compositor.get_pointer_handle(&device_id) else {
            return Ok(());
        };

        let scroll = Scroll {
            source: event.source(),
            horizontal: event.amount(Axis::Horizontal),
            vertical: event.amount(Axis::Vertical),
            horizontal_v120: event.amount_v120(Axis::Horizontal),
            vertical_v120: event.amount_v120(Axis::Vertical),
        };
        self.send_scroll(&pointer, Some(device_id), scroll, event.time_msec())
    }

    pub fn send_scroll(
        &mut self,
        pointer: &PointerHandle<Hazel>,
        device: Option<String>,
        scroll: Scroll,
        time: u32,
    ) -> std::result::Result<(), Box<dyn StdError>> {
        self.notify_idle_activity();
        let event = PointerScrollEvent {
            device,
            scroll,
            pointer: pointer.clone(),
            modifiers: self.compositor.modifiers_of_pointer(pointer),
            default_action: PreventableDefault::default(),
        };
        self.wm().input.events.emit(PointerScrollEvent::EVENT_NAME, event.clone()).into_box()?;
        if !event.default_action.is_prevented() {
            pointer.axis(self, scroll.axis_frame(time));
            pointer.frame(self);
        }
        Ok(())
    }
}
