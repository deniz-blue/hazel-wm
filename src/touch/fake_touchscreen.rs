use std::path::PathBuf;

use smithay::backend::input::{
    AbsolutePositionEvent, Device, DeviceCapability, Event, InputBackend, InputEvent, InputTime, TouchCancelEvent, TouchDownEvent, TouchEvent, TouchFrameEvent,
    TouchMotionEvent, TouchSlot, TouchUpEvent, UnusedEvent,
};

use crate::{compositor::headless_session::HeadlessHazel, input::devices::LibinputHandle};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Glass;

impl Device for Glass {
    fn id(&self) -> String {
        "glass".to_owned()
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
    finger: u32,
    across: f64,
    down: f64,
}

impl Event<Touchscreen> for Touched {
    fn time(&self) -> InputTime {
        InputTime::from_millis(1)
    }

    fn device(&self) -> Glass {
        Glass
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
        self.execute(|hazel| hazel.on_device_added(&Glass)).expect("input device");
    }

    pub fn unplug_touchscreen(&mut self) {
        self.execute(|hazel| hazel.on_device_removed(&Glass)).expect("input device");
    }

    pub fn put_finger_down(&mut self, finger: u32, across: f64, down: f64) {
        self.send_touch(InputEvent::TouchDown { event: Touched { finger, across, down } });
        self.end_touch_frame();
    }

    pub fn slide_finger(&mut self, finger: u32, across: f64, down: f64) {
        self.send_touch(InputEvent::TouchMotion { event: Touched { finger, across, down } });
        self.end_touch_frame();
    }

    pub fn lift_finger(&mut self, finger: u32) {
        self.send_touch(InputEvent::TouchUp { event: Touched { finger, across: 0.0, down: 0.0 } });
        self.end_touch_frame();
    }

    pub fn cancel_finger(&mut self, finger: u32) {
        self.send_touch(InputEvent::TouchCancel { event: Touched { finger, across: 0.0, down: 0.0 } });
        self.end_touch_frame();
    }

    fn end_touch_frame(&mut self) {
        self.send_touch(InputEvent::TouchFrame { event: Touched { finger: 0, across: 0.0, down: 0.0 } });
    }

    fn send_touch(&mut self, event: InputEvent<Touchscreen>) {
        self.execute(|hazel| hazel.process_input(event)).expect("input");
    }
}
