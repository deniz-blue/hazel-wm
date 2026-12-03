use smithay::input::{
    Seat,
    keyboard::{KeyboardHandle, ModifiersState},
    pointer::PointerHandle,
};

use crate::{
    core::{Hazel, compositor::HazelCompositor, input::devices::InputDevice},
    lua::api::input::events::InputEventCommon,
};

impl HazelCompositor {
    pub fn input_device(&self, id: &str) -> Option<&InputDevice> {
        self.input_devices.iter().find(|device| device.id == id)
    }

    pub fn readable_input_device(&self, id: &str) -> Option<&InputDevice> {
        self.input_device(id).or_else(|| self.just_removed_input_device.as_ref().filter(|device| device.id == id))
    }

    pub fn input_device_mut(&mut self, id: &str) -> Option<&mut InputDevice> {
        self.input_devices.iter_mut().find(|device| device.id == id)
    }

    fn get_seat_of(&self, device_id: &str) -> Option<Seat<Hazel>> {
        self.input_device(device_id).and_then(InputDevice::applied_seat).and_then(|seat| self.seats.get(seat).cloned())
    }

    pub fn seat_of_pointer(&self, pointer: &PointerHandle<Hazel>) -> Option<Seat<Hazel>> {
        self.seats.values().find(|seat| seat.get_pointer().as_ref() == Some(pointer)).cloned()
    }

    pub fn seat_of_keyboard(&self, keyboard: &KeyboardHandle<Hazel>) -> Option<Seat<Hazel>> {
        self.seats.values().find(|seat| seat.get_keyboard().as_ref() == Some(keyboard)).cloned()
    }

    pub fn modifiers_of_pointer(&self, pointer: &PointerHandle<Hazel>) -> ModifiersState {
        self.seat_of_pointer(pointer).and_then(|seat| seat.get_keyboard()).map(|keyboard| keyboard.modifier_state()).unwrap_or_default()
    }

    pub fn pointer_event_common(&self, pointer: &PointerHandle<Hazel>, device: Option<String>) -> InputEventCommon {
        InputEventCommon::new(device, self.modifiers_of_pointer(pointer))
    }

    pub fn get_pointer_handle(&self, device_id: &str) -> Option<(Seat<Hazel>, PointerHandle<Hazel>)> {
        self.get_seat_of(device_id).and_then(|seat| seat.get_pointer().map(|pointer| (seat, pointer)))
    }

    pub fn get_keyboard_handle(&self, device_id: &str) -> Option<(Seat<Hazel>, KeyboardHandle<Hazel>)> {
        self.get_seat_of(device_id).and_then(|seat| seat.get_keyboard().map(|keyboard| (seat, keyboard)))
    }
}
