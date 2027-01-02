#[cfg(test)]
mod fake_touchscreen;
#[cfg(test)]
mod tests;

use smithay::{
    backend::input::{AbsolutePositionEvent, Device, Event, InputBackend, TouchEvent, TouchSlot},
    input::touch::{DownEvent, MotionEvent, TouchHandle, UpEvent},
    output::Output,
    utils::{IsAlive, Logical, Point, SERIAL_COUNTER},
};

use crate::{
    compositor::{Hazel, state::HazelCompositor},
    input::devices::LibinputHandle,
    pointer::cursor::surfaces::DragIcon,
};

const BUILT_IN_CONNECTORS: [&str; 3] = ["eDP-", "LVDS-", "DSI-"];

#[derive(Debug)]
pub struct Finger {
    pub slot: TouchSlot,
    pub position: Point<f64, Logical>,
}

#[derive(Debug)]
pub struct FingerDrag {
    pub slot: TouchSlot,
    pub icon: DragIcon,
}

#[derive(Debug, Default)]
pub struct TouchState {
    pub fingers: Vec<Finger>,
    pub drag: Option<FingerDrag>,
    has_unframed_events: bool,
}

impl TouchState {
    pub fn finger(&self, slot: TouchSlot) -> Option<&Finger> {
        self.fingers.iter().find(|finger| finger.slot == slot)
    }

    pub fn dragging_finger(&self) -> Option<(&Finger, &DragIcon)> {
        let drag = self.drag.as_ref().filter(|drag| drag.icon.surface.alive())?;
        Some((self.finger(drag.slot)?, &drag.icon))
    }
}

fn screen_of_touchscreen<'a>(screens: impl Iterator<Item = &'a Output>, named_by_device: Option<&str>) -> Option<&'a Output> {
    let screens: Vec<_> = screens.collect();
    let named = named_by_device.and_then(|name| screens.iter().find(|screen| screen.name() == name));
    let built_in = || screens.iter().find(|screen| BUILT_IN_CONNECTORS.iter().any(|connector| screen.name().starts_with(connector)));
    named.or_else(built_in).or_else(|| screens.first()).copied()
}

impl HazelCompositor {
    pub fn position_touched<B: InputBackend>(&self, event: &impl AbsolutePositionEvent<B>) -> Option<Point<f64, Logical>>
    where
        B::Device: LibinputHandle,
    {
        let device = event.device().libinput_device();
        let named_by_device = device.as_ref().and_then(smithay::reexports::input::Device::output_name);
        let output = screen_of_touchscreen(self.space.outputs(), named_by_device.as_deref())?;
        let view = self.drawn_view_of(output)?;
        let transform = output.current_transform();
        let panel_size = transform.invert().transform_size(view.screen_size);
        let on_panel = event.position_transformed(panel_size);
        Some(view.canvas_point_at(transform.transform_point_in(on_panel, &panel_size.to_f64())))
    }
}

impl Hazel {
    pub fn on_touch_down<B: InputBackend>(&mut self, event: &B::TouchDownEvent)
    where
        B::Device: LibinputHandle,
    {
        self.notify_idle_activity();
        let Some((seat, touch)) = self.compositor.get_touch_handle(&event.device().id()) else { return };
        let Some(position) = self.compositor.position_touched::<B>(event) else { return };
        let under = self.compositor.input_under(position);
        let is_first_finger = self.compositor.touches.get(&touch).is_some_and(|state| state.fingers.is_empty());
        let serial = SERIAL_COUNTER.next_serial();

        if is_first_finger {
            self.dismiss_popups_outside(&seat, under.as_ref().map(|(surface, _)| surface));
        }
        let Some(state) = self.compositor.touches.get_mut(&touch) else { return };
        state.fingers.retain(|finger| finger.slot != event.slot());
        state.fingers.push(Finger { slot: event.slot(), position });
        state.has_unframed_events = true;
        touch.down(self, under, &DownEvent { slot: event.slot(), location: position, serial, time: event.time_msec() });
        if is_first_finger {
            self.focus_and_raise_under(&seat, position);
        }
    }

    pub fn on_touch_motion<B: InputBackend>(&mut self, event: &B::TouchMotionEvent)
    where
        B::Device: LibinputHandle,
    {
        self.notify_idle_activity();
        let Some((_, touch)) = self.compositor.get_touch_handle(&event.device().id()) else { return };
        let Some(position) = self.compositor.position_touched::<B>(event) else { return };
        let Some(state) = self.compositor.touches.get_mut(&touch) else { return };
        let Some(finger) = state.fingers.iter_mut().find(|finger| finger.slot == event.slot()) else { return };
        finger.position = position;
        state.has_unframed_events = true;
        let under = self.compositor.input_under(position);
        touch.motion(self, under, &MotionEvent { slot: event.slot(), location: position, time: event.time_msec() });
    }

    pub fn on_touch_up<B: InputBackend>(&mut self, event: &B::TouchUpEvent) {
        self.notify_idle_activity();
        let Some((_, touch)) = self.compositor.get_touch_handle(&event.device().id()) else { return };
        let Some(state) = self.compositor.touches.get_mut(&touch) else { return };
        if state.finger(event.slot()).is_none() {
            return;
        }
        state.has_unframed_events = true;
        touch.up(self, &UpEvent { slot: event.slot(), serial: SERIAL_COUNTER.next_serial(), time: event.time_msec() });
        if let Some(state) = self.compositor.touches.get_mut(&touch) {
            state.fingers.retain(|finger| finger.slot != event.slot());
        }
    }

    pub fn frame_touches(&mut self) {
        let unframed = self.compositor.touches.iter_mut().filter_map(|(touch, state)| std::mem::take(&mut state.has_unframed_events).then(|| touch.clone()));
        for touch in unframed.collect::<Vec<_>>() {
            touch.frame(self);
        }
    }

    pub fn cancel_touches_of(&mut self, touch: &TouchHandle<Self>) {
        let Some(state) = self.compositor.touches.get_mut(touch) else { return };
        let fingers = std::mem::take(&mut state.fingers);
        state.has_unframed_events = false;
        if fingers.is_empty() {
            return;
        }
        let time = self.compositor.presentation_clock.now().as_millis();
        // smithay's cancel only reaches touch points that had an event since the last frame.
        for finger in fingers {
            touch.motion(self, None, &MotionEvent { slot: finger.slot, location: finger.position, time });
        }
        touch.cancel(self);
    }

    pub fn cancel_all_touches(&mut self) {
        let touches: Vec<_> = self.compositor.touches.keys().cloned().collect();
        for touch in touches {
            self.cancel_touches_of(&touch);
        }
    }
}
