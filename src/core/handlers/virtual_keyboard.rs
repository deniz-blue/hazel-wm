use smithay::{
    backend::input::KeyState,
    reexports::{
        wayland_protocols_misc::zwp_virtual_keyboard_v1::server::{
            zwp_virtual_keyboard_manager_v1::{self, ZwpVirtualKeyboardManagerV1},
            zwp_virtual_keyboard_v1::{self, ZwpVirtualKeyboardV1},
        },
        wayland_server::{
            Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
            backend::{ClientId, GlobalId},
            protocol::wl_keyboard::KeymapFormat,
        },
    },
};

use crate::core::{
    GlobalHazel, Hazel,
    handlers::VirtualDeviceResource,
    input::virtual_devices::{
        VirtualDevice, VirtualInput,
        keyboard::{ModifierMasks, VirtualKeyboard},
    },
};

const VERSION: u32 = 1;
const PRESSED: u32 = 1;
const RELEASED: u32 = 0;

pub fn create_virtual_keyboard_global(display: &DisplayHandle) -> GlobalId {
    display.create_global::<Hazel, ZwpVirtualKeyboardManagerV1, ()>(VERSION, ())
}

impl GlobalDispatch<ZwpVirtualKeyboardManagerV1, ()> for Hazel {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, resource: New<ZwpVirtualKeyboardManagerV1>, (): &(), data_init: &mut DataInit<'_, Self>) {
        data_init.init(resource, ());
    }
}

impl Dispatch<ZwpVirtualKeyboardManagerV1, ()> for Hazel {
    fn request(
        state: &mut Self,
        client: &Client,
        manager: &ZwpVirtualKeyboardManagerV1,
        request: zwp_virtual_keyboard_manager_v1::Request,
        (): &(),
        display: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        let zwp_virtual_keyboard_manager_v1::Request::CreateVirtualKeyboard { seat, id } = request else { return };
        let device = state.compositor.virtual_devices.reserve_id();
        data_init.init(id, VirtualDeviceResource(device));
        let keyboard = VirtualInput::Keyboard(VirtualKeyboard { manager: manager.clone(), keymap: None });
        state.add_virtual_device(device, VirtualDevice::asked_for_by(client, display, Some(&seat), keyboard));
    }
}

impl Hazel {
    fn require_keymap(&mut self, device: u64, resource: &ZwpVirtualKeyboardV1) -> bool {
        let has_keymap = self.virtual_keymap_mut(device).is_some();
        if !has_keymap {
            resource.post_error(zwp_virtual_keyboard_v1::Error::NoKeymap, "a keymap has to come first");
        }
        has_keymap
    }
}

impl Dispatch<ZwpVirtualKeyboardV1, VirtualDeviceResource> for Hazel {
    fn request(
        state: &mut Self,
        _: &Client,
        resource: &ZwpVirtualKeyboardV1,
        request: zwp_virtual_keyboard_v1::Request,
        &VirtualDeviceResource(device): &VirtualDeviceResource,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwp_virtual_keyboard_v1::Request::Keymap { format, fd, size } if format == KeymapFormat::XkbV1 as u32 => {
                state.set_virtual_keymap(device, fd, size);
            }
            zwp_virtual_keyboard_v1::Request::Key { key, state: key_state, .. } if state.require_keymap(device, resource) => match key_state {
                PRESSED => state.on_virtual_key(device, key, KeyState::Pressed),
                RELEASED => state.on_virtual_key(device, key, KeyState::Released),
                _ => {}
            },
            zwp_virtual_keyboard_v1::Request::Modifiers { mods_depressed, mods_latched, mods_locked, group } if state.require_keymap(device, resource) => {
                state.on_virtual_modifiers(device, ModifierMasks { depressed: mods_depressed, latched: mods_latched, locked: mods_locked, group });
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, _: &ZwpVirtualKeyboardV1, &VirtualDeviceResource(device): &VirtualDeviceResource) {
        GlobalHazel::execute(state, |hazel| hazel.remove_virtual_device(device));
    }
}
