use std::error::Error as StdError;

use smithay::{
    backend::input::{ButtonState, Device, Event, InputBackend, InputTime, PointerButtonEvent as SmithayPointerButtonEvent},
    input::{Seat, pointer::PointerHandle},
    utils::{Logical, Point, SERIAL_COUNTER},
    wayland::shell::wlr_layer::KeyboardInteractivity,
};

use crate::{compositor::Hazel, keyboard::focus::FocusTarget, lua::conversions::LuaErrorExt, pointer::lua::PointerButtonEvent};

impl Hazel {
    pub fn on_pointer_button<B: InputBackend>(&mut self, event: &B::PointerButtonEvent) -> std::result::Result<(), Box<dyn StdError>> {
        let device_id = event.device().id();
        let Some((_, pointer)) = self.compositor.get_pointer_handle(&device_id) else {
            return Ok(());
        };

        self.press_pointer_button(&pointer, Some(device_id), event.button_code(), event.state(), event.time())
    }

    pub fn press_pointer_button(
        &mut self,
        pointer: &PointerHandle<Self>,
        device: Option<String>,
        button: u32,
        state: ButtonState,
        time: InputTime,
    ) -> std::result::Result<(), Box<dyn StdError>> {
        self.notify_idle_activity();
        let serial = SERIAL_COUNTER.next_serial();

        let pressed = &mut self.compositor.pointers.entry(pointer.clone()).or_default().pressed_buttons;

        if state == ButtonState::Pressed {
            pressed.push(button);
        } else if pressed.contains(&button) {
            pressed.retain(|&b| b != button);
        } else {
            return Ok(());
        }

        let event = PointerButtonEvent { common: self.compositor.pointer_event_common(pointer, device), button, state, serial, time, pointer: pointer.clone() };

        self.deliver_button_to_drawables(pointer, &event)?;
        self.wm().input.events.emit(PointerButtonEvent::EVENT_NAME, event.clone()).into_box()?;

        if !event.common.default_action.is_prevented() {
            pointer.button(self, &event.button_event());
            pointer.frame(self);
            if state == ButtonState::Pressed
                && let Some(seat) = self.compositor.seat_of_pointer(pointer)
            {
                self.focus_and_raise_under(&seat, pointer.current_location());
            }
        }
        if state == ButtonState::Released {
            self.end_window_drag_on_release(pointer);
        }

        Ok(())
    }

    fn deliver_button_to_drawables(&mut self, pointer: &PointerHandle<Self>, event: &PointerButtonEvent) -> std::result::Result<(), Box<dyn StdError>> {
        let held = self.compositor.pointers.entry(pointer.clone()).or_default().pressed_on.clone();
        let targets = if event.state == ButtonState::Released && !held.is_empty() { held } else { self.compositor.drawables_under(pointer.current_location()) };
        let received = Self::deliver_to_drawables(PointerButtonEvent::EVENT_NAME, &targets, event, &event.common.default_action)?;
        let state = self.compositor.pointers.entry(pointer.clone()).or_default();
        if state.pressed_buttons.is_empty() {
            state.pressed_on.clear();
        } else if event.state == ButtonState::Pressed {
            let newly: Vec<_> = received.into_iter().filter(|drawable| !state.pressed_on.iter().any(|held| std::rc::Rc::ptr_eq(held, drawable))).collect();
            state.pressed_on.extend(newly);
        }
        Ok(())
    }

    pub fn focus_and_raise_under(&mut self, seat: &Seat<Self>, position: Point<f64, Logical>) {
        let Some(target) = self.compositor.target_under(position) else {
            return;
        };
        if let FocusTarget::Layer(layer) = &target
            && layer.cached_state().keyboard_interactivity != KeyboardInteractivity::OnDemand
        {
            return;
        }
        self.set_keyboard_focus(seat, Some(&target));
        if let FocusTarget::Window(window) = &target {
            self.compositor.raise_window(window);
        }
    }
}
