use std::path::PathBuf;

use smithay::backend::input::{
    AbsolutePositionEvent, Device, DeviceCapability, Event, InputBackend, InputEvent, InputTime, TouchCancelEvent, TouchDownEvent, TouchEvent, TouchFrameEvent,
    TouchMotionEvent, TouchSlot, TouchUpEvent, UnusedEvent,
};

use crate::{compositor::headless_session::HeadlessHazel, input::devices::LibinputHandle};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Glass(pub &'static str);

const FIRST_GLASS: Glass = Glass("glass");
pub const SECOND_GLASS: Glass = Glass("second glass");

impl Device for Glass {
    fn id(&self) -> String {
        self.0.to_owned()
    }

    fn name(&self) -> String {
        "headless touchscreen".to_owned()
    }

    fn has_capability(&self, capability: DeviceCapability) -> bool {
        capability == DeviceCapability::Touch
    }

    fn usb_id(&self) -> Option<(u32, u32)> {
        None
    }

    fn syspath(&self) -> Option<PathBuf> {
        None
    }
}

impl LibinputHandle for Glass {
    fn libinput_device(&self) -> Option<smithay::reexports::input::Device> {
        None
    }
}

#[derive(Debug)]
struct Touched {
    glass: Glass,
    finger: u32,
    across: f64,
    down: f64,
}

impl Event<Touchscreen> for Touched {
    fn time(&self) -> InputTime {
        InputTime::from_millis(1)
    }

    fn device(&self) -> Glass {
        self.glass
    }
}

impl TouchEvent<Touchscreen> for Touched {
    fn slot(&self) -> TouchSlot {
        Some(self.finger).into()
    }
}

impl AbsolutePositionEvent<Touchscreen> for Touched {
    fn x(&self) -> f64 {
        self.across
    }

    fn y(&self) -> f64 {
        self.down
    }

    fn x_transformed(&self, width: i32) -> f64 {
        self.across * f64::from(width)
    }

    fn y_transformed(&self, height: i32) -> f64 {
        self.down * f64::from(height)
    }
}

impl TouchDownEvent<Touchscreen> for Touched {}
impl TouchMotionEvent<Touchscreen> for Touched {}
impl TouchUpEvent<Touchscreen> for Touched {}
impl TouchCancelEvent<Touchscreen> for Touched {}
impl TouchFrameEvent<Touchscreen> for Touched {}

struct Touchscreen;

impl InputBackend for Touchscreen {
    type Device = Glass;
    type KeyboardKeyEvent = UnusedEvent;
    type PointerAxisEvent = UnusedEvent;
    type PointerButtonEvent = UnusedEvent;
    type PointerMotionEvent = UnusedEvent;
    type PointerMotionAbsoluteEvent = UnusedEvent;
    type GestureSwipeBeginEvent = UnusedEvent;
    type GestureSwipeUpdateEvent = UnusedEvent;
    type GestureSwipeEndEvent = UnusedEvent;
    type GesturePinchBeginEvent = UnusedEvent;
    type GesturePinchUpdateEvent = UnusedEvent;
    type GesturePinchEndEvent = UnusedEvent;
    type GestureHoldBeginEvent = UnusedEvent;
    type GestureHoldEndEvent = UnusedEvent;
    type TouchDownEvent = Touched;
    type TouchUpEvent = Touched;
    type TouchMotionEvent = Touched;
    type TouchCancelEvent = Touched;
    type TouchFrameEvent = Touched;
    type TabletToolAxisEvent = UnusedEvent;
    type TabletToolProximityEvent = UnusedEvent;
    type TabletToolTipEvent = UnusedEvent;
    type TabletToolButtonEvent = UnusedEvent;
    type TabletPadButtonEvent = UnusedEvent;
    type TabletPadRingEvent = UnusedEvent;
    type TabletPadStripEvent = UnusedEvent;
    type SwitchToggleEvent = UnusedEvent;
    type SpecialEvent = ();
}

impl HeadlessHazel {
    pub fn plug_in_touchscreen(&mut self) {
        self.plug_in_glass(FIRST_GLASS);
    }

    pub fn plug_in_glass(&mut self, glass: Glass) {
        self.execute(|hazel| hazel.on_device_added(&glass)).expect("input device");
    }

    pub fn unplug_touchscreen(&mut self) {
        self.execute(|hazel| hazel.on_device_removed(&FIRST_GLASS)).expect("input device");
    }

    pub fn put_finger_down(&mut self, finger: u32, across: f64, down: f64) {
        self.put_finger_down_on(FIRST_GLASS, finger, across, down);
    }

    pub fn put_finger_down_on(&mut self, glass: Glass, finger: u32, across: f64, down: f64) {
        self.send_touch(InputEvent::TouchDown { event: Touched { glass, finger, across, down } });
        self.end_touch_frame(glass);
    }

    pub fn slide_finger(&mut self, finger: u32, across: f64, down: f64) {
        self.send_touch(InputEvent::TouchMotion { event: Touched { glass: FIRST_GLASS, finger, across, down } });
        self.end_touch_frame(FIRST_GLASS);
    }

    pub fn lift_finger(&mut self, finger: u32) {
        self.lift_finger_from(FIRST_GLASS, finger);
    }

    pub fn lift_finger_from(&mut self, glass: Glass, finger: u32) {
        self.send_touch(InputEvent::TouchUp { event: Touched { glass, finger, across: 0.0, down: 0.0 } });
        self.end_touch_frame(glass);
    }

    pub fn cancel_finger(&mut self, finger: u32) {
        self.send_touch(InputEvent::TouchCancel { event: Touched { glass: FIRST_GLASS, finger, across: 0.0, down: 0.0 } });
        self.end_touch_frame(FIRST_GLASS);
    }

    fn end_touch_frame(&mut self, glass: Glass) {
        self.send_touch(InputEvent::TouchFrame { event: Touched { glass, finger: 0, across: 0.0, down: 0.0 } });
    }

    fn send_touch(&mut self, event: InputEvent<Touchscreen>) {
        self.execute(|hazel| hazel.process_input(event)).expect("input");
    }
}
