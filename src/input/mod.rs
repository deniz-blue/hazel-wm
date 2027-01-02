use std::error::Error as StdError;

use smithay::backend::input::{Device, Event, InputBackend, InputEvent};

use crate::{compositor::Hazel, input::devices::LibinputHandle, pointer::gestures::GestureKind};

mod device_registry;
pub mod devices;
pub mod lua;
#[cfg(test)]
mod lua_tests;
mod release_held;
mod seat_protocol;
pub mod seats;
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

            InputEvent::TouchDown { event } => {
                self.on_touch_down::<B>(&event);
                Ok(())
            }
            InputEvent::TouchMotion { event } => {
                self.on_touch_motion::<B>(&event);
                Ok(())
            }
            InputEvent::TouchUp { event } => {
                self.on_touch_up::<B>(&event);
                Ok(())
            }
            InputEvent::TouchCancel { event } => {
                if let Some((_, touch)) = self.compositor.get_touch_handle(&event.device().id()) {
                    self.cancel_touches_of(&touch);
                }
                Ok(())
            }
            InputEvent::TouchFrame { .. } => {
                self.frame_touches();
                Ok(())
            }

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
