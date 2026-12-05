use std::{fs, io::Write, os::fd::AsFd};

use rustix::fs::{MemfdFlags, memfd_create};
use smithay::input::keyboard::xkb;
use wayland_client::protocol::{wl_output::WlOutput, wl_seat::WlSeat};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1, zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
};
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1, zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
};

use crate::{
    core::headless_session::{Recorded, TestConnection},
    lua::tests::object_data::Session,
};

mod keyboards;
mod pointers;
mod requests;

const EVDEV_ENTER: u32 = 28;
const EVDEV_Y: u32 = 21;
const EVDEV_LEFT_SHIFT: u32 = 42;
const EVDEV_LEFT_CTRL: u32 = 29;
const EVDEV_LEFT_ALT: u32 = 56;
const EVDEV_F2: u32 = 60;
const CTRL_MASK: u32 = 1 << 2;
const ALT_MASK: u32 = 1 << 3;
const SUPER_MASK: u32 = 1 << 6;
const XKB_V1: u32 = 1;
const PRESSED: u32 = 1;
const RELEASED: u32 = 0;

const RECORD_KEYS: &str = r#"
keys = {}
wm.input:on("key", function(event)
	local device = event.device
	table.insert(keys, {
		key = tostring(event.key),
		pressed = event.pressed,
		created_by = device and device.created_by,
		super = event.modifiers == Modifiers("super"),
	})
end)
"#;

fn this_program() -> String {
    fs::read_to_string("/proc/self/comm").expect("comm").trim_end_matches('\n').to_owned()
}

fn keymap_text(layout: &str) -> String {
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let keymap = xkb::Keymap::new_from_names(&context, "", "", layout, "", None, xkb::KEYMAP_COMPILE_NO_FLAGS).expect("keymap");
    keymap.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1)
}

fn upload_keymap(keyboard: &ZwpVirtualKeyboardV1, layout: &str) {
    let text = keymap_text(layout);
    let memory = memfd_create("hazel-test-keymap", MemfdFlags::CLOEXEC).expect("memfd");
    let mut file = fs::File::from(memory);
    file.write_all(text.as_bytes()).and_then(|()| file.write_all(&[0])).expect("keymap file");
    keyboard.keymap(XKB_V1, file.as_fd(), u32::try_from(text.len() + 1).expect("size"));
}

fn virtual_keyboard(client: &mut TestConnection) -> ZwpVirtualKeyboardV1 {
    let manager: ZwpVirtualKeyboardManagerV1 = client.bind();
    let seat: WlSeat = client.bind();
    let keyboard = manager.create_virtual_keyboard(&seat, &client.handle(), Recorded);
    upload_keymap(&keyboard, "de");
    keyboard
}

fn tap(keyboard: &ZwpVirtualKeyboardV1, key: u32) {
    keyboard.key(0, key, PRESSED);
    keyboard.key(0, key, RELEASED);
}

pub(super) fn virtual_pointer(client: &mut TestConnection, output: Option<usize>) -> ZwlrVirtualPointerV1 {
    let manager: ZwlrVirtualPointerManagerV1 = client.bind();
    match output {
        Some(index) => {
            let output: WlOutput = client.bind_nth(index);
            manager.create_virtual_pointer_with_output(None, Some(&output), &client.handle(), Recorded)
        }
        None => manager.create_virtual_pointer(None, &client.handle(), Recorded),
    }
}

fn virtual_devices_listed(session: &mut Session) -> usize {
    let listed = session.server.hazel.compositor.input_devices.iter().filter(|device| device.created_by.is_some());
    listed.count()
}
