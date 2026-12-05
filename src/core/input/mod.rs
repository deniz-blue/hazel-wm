use std::error::Error as StdError;

use smithay::backend::input::{InputBackend, InputEvent};

use crate::core::{
    Hazel,
    input::{devices::LibinputHandle, gestures::GestureKind},
};

pub mod cursor;
pub mod device_events;
pub mod devices;
pub mod gestures;
pub mod keyboard_events;
pub mod keyboard_leds;
pub mod lock_keys;
pub mod pointer;
pub mod pointer_constraints;
pub mod pointer_events;
pub mod pointer_grab;
pub mod pointer_surfaces;
pub mod scroll;
pub mod seats;
pub mod surface_under;
pub mod virtual_devices;

impl Hazel {
    pub fn process_input<B: InputBackend>(&mut self, event: InputEvent<B>) -> std::result::Result<(), Box<dyn StdError>>
    where
        B::Device: LibinputHandle,
    {
        match event {
            InputEvent::DeviceAdded { device } => self.on_device_added(&device),
            InputEvent::DeviceRemoved { device } => self.on_device_removed(&device),
            InputEvent::Keyboard { event } => self.on_keyboard_key::<B>(&event),

            InputEvent::PointerMotion { event } => self.on_pointer_motion::<B>(&event),
            InputEvent::PointerMotionAbsolute { event } => self.on_pointer_absolute::<B>(&event),

            InputEvent::PointerAxis { event } => self.on_pointer_axis::<B>(&event),

            InputEvent::PointerButton { event } => self.on_pointer_button::<B>(&event),

            InputEvent::GestureSwipeBegin { event } => {
                self.on_gesture_begin::<_, B>(GestureKind::Swipe, &event);
                Ok(())
            }
            InputEvent::GestureSwipeUpdate { event } => {
                self.on_swipe_update::<B>(&event);
                Ok(())
            }
            InputEvent::GestureSwipeEnd { event } => {
                self.on_gesture_end::<_, B>(GestureKind::Swipe, &event);
                Ok(())
            }
            InputEvent::GesturePinchBegin { event } => {
                self.on_gesture_begin::<_, B>(GestureKind::Pinch, &event);
                Ok(())
            }
            InputEvent::GesturePinchUpdate { event } => {
                self.on_pinch_update::<B>(&event);
                Ok(())
            }
            InputEvent::GesturePinchEnd { event } => {
                self.on_gesture_end::<_, B>(GestureKind::Pinch, &event);
                Ok(())
            }
            InputEvent::GestureHoldBegin { event } => {
                self.on_gesture_begin::<_, B>(GestureKind::Hold, &event);
                Ok(())
            }
            InputEvent::GestureHoldEnd { event } => {
                self.on_gesture_end::<_, B>(GestureKind::Hold, &event);
                Ok(())
            }

            _ => Ok(()),
        }
    }
}
