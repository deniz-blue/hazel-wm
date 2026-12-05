use std::collections::BTreeMap;

use smithay::{
    input::Seat,
    reexports::wayland_server::{Client, DisplayHandle, protocol::wl_seat::WlSeat},
};

use crate::{
    compositor::Hazel,
    input::{
        devices::{DEFAULT_SEAT_NAME, InputDevice},
        virtual_devices::{
            client_program::program_name_of,
            keyboard::{VirtualKeyboard, VirtualKeymap},
            keymap_loans::KeymapLoans,
            pointer::VirtualPointer,
        },
    },
};

pub mod admission;
mod client_program;
pub mod keyboard;
pub mod keyboard_protocol;
mod keyboard_requests;
pub mod keymap_loans;
pub mod lua;
#[cfg(test)]
pub mod lua_tests;
pub mod pointer;
pub mod pointer_protocol;
mod pointer_requests;

pub struct VirtualDeviceResource(pub u64);

#[derive(Default)]
pub struct VirtualDevices {
    last_id: u64,
    pub devices: BTreeMap<u64, VirtualDevice>,
    pub keymap_loans: KeymapLoans,
}

pub struct VirtualDevice {
    pub created_by: String,
    pub seat: String,
    pub admission: Admission,
    pub input: VirtualInput,
}

impl VirtualDevice {
    pub fn asked_for_by(client: &Client, display: &DisplayHandle, seat: Option<&WlSeat>, input: VirtualInput) -> Self {
        let seat = seat.and_then(Seat::<Hazel>::from_resource).map_or_else(|| DEFAULT_SEAT_NAME.to_owned(), |seat| seat.name().to_owned());
        Self { created_by: program_name_of(client, display), seat, admission: Admission::Waiting, input }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admission {
    Waiting,
    Allowed,
    Refused,
}

pub enum VirtualInput {
    Keyboard(VirtualKeyboard),
    Pointer(VirtualPointer),
}

impl VirtualInput {
    pub const fn capability_name(&self) -> &'static str {
        match self {
            Self::Keyboard(_) => "keyboard",
            Self::Pointer(_) => "pointer",
        }
    }

    pub const fn keymap(&self) -> Option<&VirtualKeymap> {
        match self {
            Self::Keyboard(keyboard) => keyboard.keymap.as_ref(),
            Self::Pointer(_) => None,
        }
    }
}

pub fn backend_id_of_virtual_device(id: u64) -> String {
    format!("virtual-{id}")
}

impl VirtualDevices {
    pub fn reserve_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }

    pub fn keyboard_mut(&mut self, id: u64) -> Option<&mut VirtualKeyboard> {
        match &mut self.devices.get_mut(&id)?.input {
            VirtualInput::Keyboard(keyboard) => Some(keyboard),
            VirtualInput::Pointer(_) => None,
        }
    }

    pub fn pointer(&self, id: u64) -> Option<&VirtualPointer> {
        match &self.devices.get(&id)?.input {
            VirtualInput::Pointer(pointer) => Some(pointer),
            VirtualInput::Keyboard(_) => None,
        }
    }

    pub fn pointer_mut(&mut self, id: u64) -> Option<&mut VirtualPointer> {
        match &mut self.devices.get_mut(&id)?.input {
            VirtualInput::Pointer(pointer) => Some(pointer),
            VirtualInput::Keyboard(_) => None,
        }
    }

    pub fn allowed_keyboards_on(&self, input_devices: &[InputDevice], seat: &str) -> impl Iterator<Item = &VirtualKeymap> {
        self.devices.iter().filter_map(move |(&id, device)| {
            let backend_id = backend_id_of_virtual_device(id);
            let on_seat = input_devices.iter().any(|input| input.backend_id == backend_id && input.applied_seat() == Some(seat));
            on_seat.then(|| device.input.keymap()).flatten()
        })
    }

    pub fn is_allowed(&self, id: u64) -> bool {
        self.devices.get(&id).is_some_and(|device| device.admission == Admission::Allowed)
    }
}
