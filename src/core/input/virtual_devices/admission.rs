use smithay::reexports::{wayland_protocols_misc::zwp_virtual_keyboard_v1::server::zwp_virtual_keyboard_manager_v1, wayland_server::Resource};
use tracing::{error, info};

use crate::{
    core::{
        Hazel,
        input::{
            devices::InputDevice,
            virtual_devices::{Admission, VirtualDevice, VirtualInput, backend_id_of_virtual_device},
        },
    },
    lua::api::input::virtual_device_request::VirtualDeviceRequest,
};

impl Hazel {
    pub fn add_virtual_device(&mut self, id: u64, device: VirtualDevice) {
        info!("{} asks for a virtual {}", device.created_by, device.input.capability_name());
        self.compositor.virtual_devices.devices.insert(id, device);
        self.ask_about_virtual_device(id);
    }

    pub fn ask_again_about_waiting_virtual_devices(&mut self) {
        let devices = &self.compositor.virtual_devices.devices;
        let waiting: Vec<u64> = devices.iter().filter(|(_, device)| device.admission == Admission::Waiting).map(|(id, _)| *id).collect();
        for id in waiting {
            self.ask_about_virtual_device(id);
        }
    }

    fn ask_about_virtual_device(&mut self, id: u64) {
        let Some(device) = self.compositor.virtual_devices.devices.get(&id) else { return };
        let request = VirtualDeviceRequest::new(id, device.created_by.clone(), device.input.capability_name());
        let default_action = request.default_action.clone();
        if let Err(e) = self.wm().input.events.emit(VirtualDeviceRequest::EVENT_NAME, request) {
            error!("virtual_device_request handlers failed: {e}");
        }
        if !default_action.is_prevented() {
            self.allow_virtual_device(id);
        }
    }

    pub fn allow_virtual_device(&mut self, id: u64) {
        let Some(device) = self.compositor.virtual_devices.devices.get_mut(&id).filter(|device| device.admission == Admission::Waiting) else {
            return;
        };
        device.admission = Admission::Allowed;
        let added = InputDevice::of_program(backend_id_of_virtual_device(id), &device.created_by, device.input.capability_name(), &device.seat);
        self.add_input_device(added);
    }

    pub fn refuse_virtual_device(&mut self, id: u64) {
        let Some(device) = self.compositor.virtual_devices.devices.get_mut(&id).filter(|device| device.admission == Admission::Waiting) else {
            return;
        };
        device.admission = Admission::Refused;
        info!("Refused {} a virtual {}", device.created_by, device.input.capability_name());
        if let VirtualInput::Keyboard(keyboard) = &device.input {
            keyboard.manager.post_error(zwp_virtual_keyboard_manager_v1::Error::Unauthorized, "the compositor refused this virtual keyboard");
        }
    }

    pub fn remove_virtual_device(&mut self, id: u64) {
        self.release_keys_of_virtual_keyboard(id);
        self.release_buttons_of_virtual_pointer(id);
        self.return_keymaps_lent_by(id);
        if self.compositor.virtual_devices.is_allowed(id)
            && let Err(e) = self.remove_input_device(&backend_id_of_virtual_device(id))
        {
            error!("Could not remove virtual device {id}: {e}");
        }
        self.compositor.virtual_devices.devices.remove(&id);
    }
}
