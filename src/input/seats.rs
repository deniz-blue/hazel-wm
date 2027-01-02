use smithay::{
    input::{
        Seat,
        keyboard::{KeyboardHandle, ModifiersState, XkbConfig},
        pointer::PointerHandle,
        touch::TouchHandle,
    },
    reexports::wayland_server::DisplayHandle,
};

use crate::{
    compositor::{Hazel, state::HazelCompositor},
    input::{
        devices::{DEFAULT_SEAT_NAME, InputDevice},
        lua::events::InputEventCommon,
    },
    keyboard::settings::KeyboardSettings,
    pointer::state::PointerState,
    touch::TouchState,
};

impl HazelCompositor {
    pub fn create_seat(&mut self, display_handle: &DisplayHandle, name: &str) -> Seat<Hazel> {
        let seat = self.protocols.seat_state.new_wl_seat(display_handle, name.to_owned());
        self.seats.insert(name.to_owned(), seat.clone());
        seat
    }

    pub fn create_default_seat(&mut self, display_handle: &DisplayHandle) {
        let mut seat = self.create_seat(display_handle, DEFAULT_SEAT_NAME);
        if let Err(e) = self.add_seat_keyboard(&mut seat, &KeyboardSettings::default()) {
            tracing::error!("Could not add a keyboard to seat {DEFAULT_SEAT_NAME}: {e}");
        }
        self.add_seat_pointer(&mut seat);
    }

    pub fn add_seat_keyboard(&mut self, seat: &mut Seat<Hazel>, settings: &KeyboardSettings) -> Result<KeyboardHandle<Hazel>, smithay::input::keyboard::Error> {
        let config = XkbConfig { layout: &settings.layout, ..XkbConfig::default() };
        let keyboard = seat.add_keyboard(config, settings.repeat.delay, settings.repeat.rate)?;
        self.seat_keyboard_settings.insert(seat.name().to_owned(), settings.clone());
        Ok(keyboard)
    }

    pub fn add_seat_pointer(&mut self, seat: &mut Seat<Hazel>) -> PointerHandle<Hazel> {
        let pointer = seat.add_pointer();
        self.pointers.insert(pointer.clone(), PointerState::new());
        pointer
    }

    pub fn add_seat_touch(&mut self, seat: &mut Seat<Hazel>) -> TouchHandle<Hazel> {
        let touch = seat.add_touch();
        self.touches.insert(touch.clone(), TouchState::default());
        touch
    }

    pub fn input_device(&self, id: u64) -> Option<&InputDevice> {
        self.input_devices.iter().find(|device| device.id == id)
    }

    pub fn input_device_with_backend_id(&self, backend_id: &str) -> Option<&InputDevice> {
        self.input_devices.iter().find(|device| device.backend_id == backend_id)
    }

    pub fn readable_input_device(&self, id: u64) -> Option<&InputDevice> {
        self.input_device(id).or_else(|| self.just_removed_input_device.as_ref().filter(|device| device.id == id))
    }

    pub fn input_device_mut(&mut self, id: u64) -> Option<&mut InputDevice> {
        self.input_devices.iter_mut().find(|device| device.id == id)
    }

    fn get_seat_of(&self, backend_id: &str) -> Option<Seat<Hazel>> {
        self.input_device_with_backend_id(backend_id).and_then(InputDevice::applied_seat).and_then(|seat| self.seats.get(seat).cloned())
    }

    pub fn seat_of_pointer(&self, pointer: &PointerHandle<Hazel>) -> Option<Seat<Hazel>> {
        self.seats.values().find(|seat| seat.get_pointer().as_ref() == Some(pointer)).cloned()
    }

    pub fn seat_of_keyboard(&self, keyboard: &KeyboardHandle<Hazel>) -> Option<Seat<Hazel>> {
        self.seats.values().find(|seat| seat.get_keyboard().as_ref() == Some(keyboard)).cloned()
    }

    pub fn modifiers_of_seat(&self, seat: &Seat<Hazel>) -> ModifiersState {
        let Some(keyboard) = seat.get_keyboard() else { return ModifiersState::default() };
        self.modifiers_held_on(&keyboard)
    }

    pub fn modifiers_of_pointer(&self, pointer: &PointerHandle<Hazel>) -> ModifiersState {
        self.seat_of_pointer(pointer).map(|seat| self.modifiers_of_seat(&seat)).unwrap_or_default()
    }

    pub fn modifiers_held_on(&self, keyboard: &KeyboardHandle<Hazel>) -> ModifiersState {
        let mut held = keyboard.modifier_state();
        let Some(seat) = self.seat_of_keyboard(keyboard) else { return held };
        for virtual_keymap in self.virtual_devices.allowed_keyboards_on(&self.input_devices, seat.name()) {
            let added = virtual_keymap.modifiers();
            held.shift |= added.shift;
            held.ctrl |= added.ctrl;
            held.alt |= added.alt;
            held.logo |= added.logo;
            held.iso_level3_shift |= added.iso_level3_shift;
        }
        held
    }

    pub fn pointer_event_common(&self, pointer: &PointerHandle<Hazel>, device: Option<String>) -> InputEventCommon {
        let device = device.and_then(|backend_id| self.input_device_with_backend_id(&backend_id)).map(|device| device.id);
        InputEventCommon::new(device, self.modifiers_of_pointer(pointer))
    }

    pub fn get_pointer_handle(&self, backend_id: &str) -> Option<(Seat<Hazel>, PointerHandle<Hazel>)> {
        self.get_seat_of(backend_id).and_then(|seat| seat.get_pointer().map(|pointer| (seat, pointer)))
    }

    pub fn get_touch_handle(&self, backend_id: &str) -> Option<(Seat<Hazel>, TouchHandle<Hazel>)> {
        self.get_seat_of(backend_id).and_then(|seat| seat.get_touch().map(|touch| (seat, touch)))
    }

    pub fn get_keyboard_handle(&self, backend_id: &str) -> Option<(Seat<Hazel>, KeyboardHandle<Hazel>)> {
        self.get_seat_of(backend_id).and_then(|seat| seat.get_keyboard().map(|keyboard| (seat, keyboard)))
    }
}

#[cfg(test)]
mod tests {
    use wayland_client::protocol::wl_seat::WlSeat;

    use crate::compositor::headless_session::HeadlessHazel;

    #[test]
    fn a_fresh_compositor_advertises_a_seat_with_keyboard_and_pointer_before_any_device() {
        let mut server = HeadlessHazel::start();
        let mut client = server.connect();
        let seat: WlSeat = client.bind();
        client.roundtrip(&mut server).unwrap();
        assert!(server.hazel.compositor.input_devices.is_empty());
        assert!(client.has_received("wl_seat.Name"), "{:?}", client.client.received);
        assert!(client.has_received("Pointer") && client.has_received("Keyboard"), "{:?}", client.client.received);
        drop(seat);
    }

    #[test]
    fn unplugging_every_device_leaves_the_default_seat_and_its_keyboard_and_pointer() {
        let mut server = HeadlessHazel::start();
        server.plug_in_keyboard_and_pointer();
        server.unplug_keyboard_and_pointer();
        server.turn();
        let seat = &server.hazel.compositor.seats["seat0"];
        assert!(seat.get_keyboard().is_some() && seat.get_pointer().is_some());
    }
}
