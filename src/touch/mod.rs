#[cfg(test)]
mod fake_touchscreen;
pub mod lua;
#[cfg(test)]
mod lua_tests;
#[cfg(test)]
mod tests;

use std::{
    error::Error as StdError,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

use smithay::{
    backend::input::{AbsolutePositionEvent, Device, Event, InputBackend, InputTime, TouchEvent as BackendTouchEvent, TouchSlot},
    input::{
        Seat,
        touch::{DownEvent, MotionEvent, TouchHandle, UpEvent},
    },
    output::Output,
    utils::{IsAlive, Logical, Point, SERIAL_COUNTER, Serial},
};
use tracing::error;

use crate::{
    compositor::{Hazel, state::HazelCompositor},
    drawing::store::SharedDrawable,
    input::{
        devices::{InputDevice, LibinputHandle},
        lua::events::{InputEventCommon, PreventableDefault},
    },
    lua::conversions::LuaErrorExt,
    pointer::cursor::surfaces::DragIcon,
    touch::lua::TouchEvent,
    window::drag::WindowDrag,
};

const BUILT_IN_CONNECTORS: [&str; 3] = ["eDP-", "LVDS-", "DSI-"];

#[derive(Clone, Copy)]
pub struct TouchedPoint {
    position: Point<f64, Logical>,
    output_position: Point<f64, Logical>,
}

pub struct Finger {
    id: u64,
    pub slot: TouchSlot,
    device: Option<u64>,
    slot_on_device: TouchSlot,
    down_serial: Serial,
    pub down_position: Point<f64, Logical>,
    pub position: Point<f64, Logical>,
    output_position: Point<f64, Logical>,
    reaches_app: bool,
    drawables: Vec<SharedDrawable>,
    pub window_drag: Option<WindowDrag>,
}

impl Finger {
    fn is_from(&self, device: Option<u64>, slot_on_device: TouchSlot) -> bool {
        self.device == device && self.slot_on_device == slot_on_device
    }
}

#[derive(Debug)]
pub struct FingerDrag {
    pub slot: TouchSlot,
    pub icon: DragIcon,
}

#[derive(Default)]
pub struct TouchState {
    pub fingers: Vec<Finger>,
    pub drag: Option<FingerDrag>,
    has_unframed_events: bool,
}

impl TouchState {
    pub fn finger(&self, slot: TouchSlot) -> Option<&Finger> {
        self.fingers.iter().find(|finger| finger.slot == slot)
    }

    pub fn finger_by_id(&mut self, id: u64) -> Option<&mut Finger> {
        self.fingers.iter_mut().find(|finger| finger.id == id)
    }

    pub fn app_finger_pressed_with(&self, serial: Serial) -> Option<u64> {
        self.fingers.iter().find(|finger| finger.reaches_app && finger.down_serial == serial).map(|finger| finger.id)
    }

    pub fn dragging_finger(&self) -> Option<(&Finger, &DragIcon)> {
        let drag = self.drag.as_ref().filter(|drag| drag.icon.surface.alive())?;
        Some((self.finger(drag.slot)?, &drag.icon))
    }

    fn finger_from(&mut self, device: Option<u64>, slot_on_device: TouchSlot) -> Option<&mut Finger> {
        self.fingers.iter_mut().find(|finger| finger.is_from(device, slot_on_device))
    }

    fn take_finger(&mut self, id: u64) -> Option<Finger> {
        let index = self.fingers.iter().position(|finger| finger.id == id)?;
        Some(self.fingers.remove(index))
    }

    fn unused_slot(&self) -> TouchSlot {
        (0..=u32::MAX).find(|&number| self.finger(Some(number).into()).is_none()).into()
    }
}

fn screen_of_touchscreen<'a>(screens: impl Iterator<Item = &'a Output>, set_by_config: Option<&str>, named_by_system: Option<&str>) -> Option<&'a Output> {
    let screens: Vec<_> = screens.collect();
    let named = |wanted: Option<&str>| wanted.and_then(|name| screens.iter().find(|screen| screen.name() == name));
    let built_in = || screens.iter().find(|screen| BUILT_IN_CONNECTORS.iter().any(|connector| screen.name().starts_with(connector)));
    named(set_by_config).or_else(|| named(named_by_system)).or_else(built_in).or_else(|| screens.first()).copied()
}

impl HazelCompositor {
    pub fn position_touched<B: InputBackend>(&self, event: &impl AbsolutePositionEvent<B>) -> Option<TouchedPoint>
    where
        B::Device: LibinputHandle,
    {
        let device = event.device();
        let libinput = device.libinput_device();
        let named_by_system = libinput.as_ref().and_then(smithay::reexports::input::Device::output_name);
        let set_by_config = self.input_device_with_backend_id(&device.id()).and_then(InputDevice::chosen_output);
        let output = screen_of_touchscreen(self.space.outputs(), set_by_config, named_by_system.as_deref())?;
        let view = self.drawn_view_of(output)?;
        let transform = output.current_transform();
        let panel_size = transform.invert().transform_size(view.screen_size);
        let on_panel = event.position_transformed(panel_size);
        let output_position = transform.transform_point_in(on_panel, &panel_size.to_f64());
        Some(TouchedPoint { position: view.canvas_point_at(output_position), output_position })
    }

    fn touch_event(&self, seat: &Seat<Hazel>, finger: &Finger, time: InputTime) -> TouchEvent {
        TouchEvent {
            common: InputEventCommon::new(finger.device, self.modifiers_of_seat(seat)),
            finger: finger.id,
            position: finger.position,
            output_position: finger.output_position,
            time,
            seat: seat.clone(),
        }
    }

    fn finger_event(&self, seat: &Seat<Hazel>, touch: &TouchHandle<Hazel>, id: u64, time: InputTime) -> Option<(TouchEvent, Vec<SharedDrawable>)> {
        let finger = self.touches.get(touch)?.fingers.iter().find(|finger| finger.id == id)?;
        Some((self.touch_event(seat, finger, time), finger.drawables.clone()))
    }

    fn touching(&mut self, touch: &TouchHandle<Hazel>, id: u64) -> Option<&mut Finger> {
        self.touches.get_mut(touch)?.finger_by_id(id)
    }
}

type Handled = std::result::Result<(), Box<dyn StdError>>;

fn number_for_a_new_finger() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Hazel {
    pub fn on_touch_down<B: InputBackend>(&mut self, event: &B::TouchDownEvent) -> Handled
    where
        B::Device: LibinputHandle,
    {
        self.notify_idle_activity();
        let backend_id = event.device().id();
        let Some((seat, touch)) = self.compositor.get_touch_handle(&backend_id) else { return Ok(()) };
        let Some(point) = self.compositor.position_touched::<B>(event) else { return Ok(()) };
        let device = self.compositor.input_device_with_backend_id(&backend_id).map(|device| device.id);
        let drawables = self.compositor.drawables_under(point.position);
        let Some(state) = self.compositor.touches.get_mut(&touch) else { return Ok(()) };
        state.fingers.retain(|finger| !finger.is_from(device, event.slot()));
        let id = number_for_a_new_finger();
        state.fingers.push(Finger {
            id,
            slot: state.unused_slot(),
            device,
            slot_on_device: event.slot(),
            down_serial: SERIAL_COUNTER.next_serial(),
            down_position: point.position,
            position: point.position,
            output_position: point.output_position,
            reaches_app: false,
            drawables,
            window_drag: None,
        });

        let Some((down, mut drawables)) = self.compositor.finger_event(&seat, &touch, id, event.time()) else { return Ok(()) };
        let received = Self::deliver_to_drawables("touch_down", &drawables, &down, &down.common.default_action)?;
        if down.common.default_action.is_prevented()
            && let Some(stopped_at) = received.last()
            && let Some(index) = drawables.iter().position(|drawable| Rc::ptr_eq(drawable, stopped_at))
        {
            drawables.truncate(index + 1);
            if let Some(finger) = self.compositor.touching(&touch, id) {
                finger.drawables = drawables;
            }
        }
        self.wm().input.events.emit("touch_down", down.clone()).into_box()?;
        if !down.common.default_action.is_prevented() {
            self.send_finger_to_app(&seat, &touch, id, event.time());
        }
        Ok(())
    }

    fn send_finger_to_app(&mut self, seat: &Seat<Self>, touch: &TouchHandle<Self>, id: u64, time: InputTime) {
        let Some(state) = self.compositor.touches.get_mut(touch) else { return };
        let is_first_of_apps = !state.fingers.iter().any(|finger| finger.reaches_app);
        let Some(finger) = state.finger_by_id(id) else { return };
        finger.reaches_app = true;
        let (slot, location, serial) = (finger.slot, finger.position, finger.down_serial);
        let under = self.compositor.input_under(location);

        if is_first_of_apps {
            self.dismiss_popups_outside(seat, under.as_ref().map(|(surface, _)| surface));
        }
        let Some(state) = self.compositor.touches.get_mut(touch) else { return };
        state.has_unframed_events = true;
        touch.down(self, under, &DownEvent { slot, location, serial, time });
        if is_first_of_apps {
            self.focus_and_raise_under(seat, location);
        }
    }

    pub fn on_touch_motion<B: InputBackend>(&mut self, event: &B::TouchMotionEvent) -> Handled
    where
        B::Device: LibinputHandle,
    {
        self.notify_idle_activity();
        let backend_id = event.device().id();
        let Some((seat, touch)) = self.compositor.get_touch_handle(&backend_id) else { return Ok(()) };
        let Some(point) = self.compositor.position_touched::<B>(event) else { return Ok(()) };
        let device = self.compositor.input_device_with_backend_id(&backend_id).map(|device| device.id);
        let Some(finger) = self.compositor.touches.get_mut(&touch).and_then(|state| state.finger_from(device, event.slot())) else { return Ok(()) };
        finger.position = point.position;
        finger.output_position = point.output_position;
        let id = finger.id;

        let Some((motion, drawables)) = self.compositor.finger_event(&seat, &touch, id, event.time()) else { return Ok(()) };
        Self::deliver_to_drawables("touch_move", &drawables, &motion, &motion.common.default_action)?;
        self.wm().input.events.emit("touch_move", motion.clone()).into_box()?;
        if motion.common.default_action.is_prevented() {
            return Ok(());
        }

        let Some(finger) = self.compositor.touching(&touch, id) else { return Ok(()) };
        if finger.window_drag.is_some() {
            self.continue_finger_drag(&touch, id);
        } else if finger.reaches_app {
            let (slot, location) = (finger.slot, finger.position);
            let under = self.compositor.input_under(location);
            if let Some(state) = self.compositor.touches.get_mut(&touch) {
                state.has_unframed_events = true;
            }
            touch.motion(self, under, &MotionEvent { slot, location, time: event.time() });
        }
        Ok(())
    }

    pub fn on_touch_up<B: InputBackend>(&mut self, event: &B::TouchUpEvent) -> Handled {
        self.notify_idle_activity();
        let backend_id = event.device().id();
        let Some((seat, touch)) = self.compositor.get_touch_handle(&backend_id) else { return Ok(()) };
        let device = self.compositor.input_device_with_backend_id(&backend_id).map(|device| device.id);
        let Some(id) = self.compositor.touches.get_mut(&touch).and_then(|state| state.finger_from(device, event.slot())).map(|finger| finger.id) else {
            return Ok(());
        };

        let Some((up, drawables)) = self.compositor.finger_event(&seat, &touch, id, event.time()) else { return Ok(()) };
        Self::deliver_to_drawables("touch_up", &drawables, &up, &PreventableDefault::default())?;
        self.wm().input.events.emit("touch_up", up).into_box()?;

        let Some(state) = self.compositor.touches.get_mut(&touch) else { return Ok(()) };
        let Some(finger) = state.take_finger(id) else { return Ok(()) };
        if finger.reaches_app {
            state.has_unframed_events = true;
            touch.up(self, &UpEvent { slot: finger.slot, serial: SERIAL_COUNTER.next_serial(), time: event.time() });
        }
        Ok(())
    }

    pub fn frame_touches(&mut self) {
        let unframed = self.compositor.touches.iter_mut().filter_map(|(touch, state)| std::mem::take(&mut state.has_unframed_events).then(|| touch.clone()));
        for touch in unframed.collect::<Vec<_>>() {
            touch.frame(self);
        }
    }

    pub fn take_fingers_from_apps(&mut self, touch: &TouchHandle<Self>) {
        let Some(state) = self.compositor.touches.get_mut(touch) else { return };
        let taken: Vec<_> = state
            .fingers
            .iter_mut()
            .filter(|finger| finger.reaches_app)
            .map(|finger| {
                finger.reaches_app = false;
                (finger.slot, finger.position)
            })
            .collect();
        state.has_unframed_events = false;
        if taken.is_empty() {
            return;
        }
        let time = self.compositor.input_time_now();
        // smithay's cancel only reaches touch points that had an event since the last frame.
        for (slot, location) in taken {
            touch.motion(self, None, &MotionEvent { slot, location, time });
        }
        touch.cancel(self);
    }

    pub fn cancel_touches_of(&mut self, touch: &TouchHandle<Self>) {
        self.take_fingers_from_apps(touch);
        let Some(state) = self.compositor.touches.get_mut(touch) else { return };
        let fingers = std::mem::take(&mut state.fingers);
        let Some(seat) = self.compositor.seats.values().find(|seat| seat.get_touch().as_ref() == Some(touch)).cloned() else { return };
        for finger in fingers {
            let event = self.compositor.touch_event(&seat, &finger, self.compositor.input_time_now());
            if let Err(e) = self.offer_cancel_to_lua(&finger.drawables, event) {
                error!("touch_cancel handlers failed: {e}");
            }
        }
    }

    fn offer_cancel_to_lua(&mut self, drawables: &[SharedDrawable], event: TouchEvent) -> Handled {
        Self::deliver_to_drawables("touch_cancel", drawables, &event, &PreventableDefault::default())?;
        self.wm().input.events.emit("touch_cancel", event).into_box()
    }

    pub fn cancel_touches_left_behind(&mut self, seat_name: &str) {
        let Some(touch) = self.compositor.seats.get(seat_name).and_then(Seat::get_touch) else { return };
        let has_left =
            |finger: &Finger| finger.device.is_some_and(|id| self.compositor.input_device(id).and_then(InputDevice::applied_seat) != Some(seat_name));
        if self.compositor.touches.get(&touch).is_some_and(|state| state.fingers.iter().any(has_left)) {
            self.cancel_touches_of(&touch);
        }
    }

    pub fn cancel_all_touches(&mut self) {
        let touches: Vec<_> = self.compositor.touches.keys().cloned().collect();
        for touch in touches {
            self.cancel_touches_of(&touch);
        }
    }
}
