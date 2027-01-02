use smithay::backend::input::{InputTime, KeyState, Keycode};
use wayland_client::protocol::wl_seat::WlSeat;

use crate::{
    compositor::headless_session::{Recorded, TestConnection},
    input::virtual_devices::lua_tests::{
        ALT_MASK, CTRL_MASK, EVDEV_ENTER, EVDEV_F2, EVDEV_LEFT_ALT, EVDEV_LEFT_CTRL, EVDEV_LEFT_SHIFT, EVDEV_Y, PRESSED, RECORD_KEYS, SUPER_MASK, tap,
        this_program, virtual_devices_listed, virtual_keyboard,
    },
    lua::tests::session::Session,
};

fn focused_app(session: &mut Session) -> TestConnection {
    let mut app = session.server.connect();
    let seat: WlSeat = app.bind();
    seat.get_keyboard(&app.handle(), Recorded);
    app.map_window(&mut session.server, (200, 150));
    session.run("wm.input.seats:default():focus(wm.windows[1])");
    app.roundtrip(&mut session.server).unwrap();
    app.client.received.clear();
    app
}

fn keyboard_events(app: &TestConnection) -> Vec<String> {
    let events = app.client.received.iter().filter(|event| event.starts_with("wl_keyboard."));
    events
        .map(|event| {
            let name = event.trim_start_matches("wl_keyboard.").split(' ').next().unwrap_or_default();
            let key = event.split_once("key: ").map(|(_, rest)| rest.split(',').next().unwrap_or_default());
            key.map_or_else(|| name.to_owned(), |key| format!("{name} {key}"))
        })
        .collect()
}

fn keymap_sizes(app: &TestConnection) -> Vec<String> {
    let keymaps = app.client.received.iter().filter(|event| event.starts_with("wl_keyboard.Keymap"));
    keymaps.filter_map(|event| event.split_once("size: ")).map(|(_, size)| size.trim_end_matches([' ', '}']).to_owned()).collect()
}

#[test]
fn a_key_reaches_lua_decoded_with_the_virtual_keyboards_own_keymap() {
    let mut session = Session::start("virtual-key");
    session.run(RECORD_KEYS);
    let mut client = session.server.connect();
    let keyboard = virtual_keyboard(&mut client);
    tap(&keyboard, EVDEV_Y);
    client.roundtrip(&mut session.server).unwrap();
    session.run(&format!(
        r#"
        local press, release = keys[1], keys[2]
        assert(#keys == 2 and press.key == "z" and press.pressed and not release.pressed, press.key)
        assert(press.created_by == {program:?}, press.created_by)
        local device = wm.input.devices[2]
        assert(device.name == {program:?} .. " virtual keyboard", device.name)
        assert(device.capabilities == Set("keyboard") and device.seat.name == "seat0")
        assert(wm.input.devices[1].created_by == nil)
        "#,
        program = this_program()
    ));
}

#[test]
fn a_super_combo_runs_a_lua_shortcut_and_stays_from_the_app() {
    let mut session = Session::start("virtual-shortcut");
    let mut app = focused_app(&mut session);
    session.run(
        r#"
        wm.input:on("key", function(event)
            if event.raw_key == Key.Return and event.modifiers == Modifiers("super") then
                event:prevent_default()
                if event.pressed then
                    runs = (runs or 0) + 1
                    held = tostring(event.keyboard.modifiers == Modifiers("super") and event.keyboard.pressed.Return)
                end
            end
        end)
        "#,
    );
    let mut client = session.server.connect();
    let keyboard = virtual_keyboard(&mut client);
    keyboard.modifiers(SUPER_MASK, 0, 0, 0);
    tap(&keyboard, EVDEV_ENTER);
    keyboard.modifiers(0, 0, 0, 0);
    client.roundtrip(&mut session.server).unwrap();
    app.roundtrip(&mut session.server).unwrap();
    session.run(r#"assert(runs == 1 and held == "true", held)"#);
    let events = keyboard_events(&app);
    assert!(!events.iter().any(|event| event.starts_with("Key ")), "{events:?}");
}

#[test]
fn ctrl_alt_f2_from_a_virtual_keyboard_reaches_lua_and_the_app_without_switching_vt() {
    let mut session = Session::start("virtual-vt");
    let mut app = focused_app(&mut session);
    session.run(RECORD_KEYS);
    let mut client = session.server.connect();
    let keyboard = virtual_keyboard(&mut client);
    keyboard.modifiers(CTRL_MASK | ALT_MASK, 0, 0, 0);
    tap(&keyboard, EVDEV_F2);
    client.roundtrip(&mut session.server).unwrap();
    app.roundtrip(&mut session.server).unwrap();
    session.run(r#"assert(#keys == 2 and keys[1].key == "XF86Switch_VT_2", keys[1].key)"#);
    let events = keyboard_events(&app);
    assert_eq!(events.iter().filter(|event| *event == "Key 60").count(), 2, "{events:?}");
    assert_eq!(session.server.requested_vt_switches(), [0_u32; 0]);
}

#[test]
fn ctrl_alt_f2_from_a_plugged_in_keyboard_switches_vt() {
    let mut session = Session::start("hardware-vt");
    session.server.execute(|hazel| {
        let (_, keyboard) = hazel.compositor.get_keyboard_handle("headless").expect("keyboard");
        for evdev_code in [EVDEV_LEFT_CTRL, EVDEV_LEFT_ALT, EVDEV_F2] {
            let keycode = Keycode::new(evdev_code + 8);
            hazel.press_key(&keyboard, Some("headless".to_owned()), keycode, KeyState::Pressed, InputTime::from_millis(0)).expect("key");
        }
    });
    assert_eq!(session.server.requested_vt_switches(), [2]);
}

#[test]
fn the_focused_app_reads_virtual_keys_with_their_keymap_and_later_keys_with_the_seats() {
    let mut session = Session::start("virtual-keymap");
    let mut app = focused_app(&mut session);
    let mut client = session.server.connect();
    let keyboard = virtual_keyboard(&mut client);
    tap(&keyboard, EVDEV_Y);
    tap(&keyboard, EVDEV_Y);
    client.roundtrip(&mut session.server).unwrap();
    session.run("wm.input.seats:default().keyboard:press(Key.a)");
    app.roundtrip(&mut session.server).unwrap();
    let events = keyboard_events(&app);
    let tapped = ["Modifiers", "Key 21"];
    let expected = [&["Keymap"][..], &tapped, &tapped, &tapped, &tapped, &["Keymap", "Modifiers", "Key 30"]].concat();
    assert_eq!(events, expected);
    let sizes = keymap_sizes(&app);
    assert_ne!(sizes[0], sizes[1], "the virtual keymap, then the seat's");
}

#[test]
fn a_disconnect_releases_what_was_held_hands_the_keymap_back_and_fires_removed() {
    let mut session = Session::start("virtual-removed");
    let mut app = focused_app(&mut session);
    session.run(RECORD_KEYS);
    session.run(r#"wm.input:on("new_device", function(device) device:on("removed", function(gone) removed = gone.name end) end)"#);
    let mut client = session.server.connect();
    let keyboard = virtual_keyboard(&mut client);
    keyboard.key(0, EVDEV_LEFT_SHIFT, PRESSED);
    client.roundtrip(&mut session.server).unwrap();
    assert_eq!(virtual_devices_listed(&mut session), 1);
    session.server.disconnect(client);
    session.turn_until("removed ~= nil");
    app.roundtrip(&mut session.server).unwrap();
    assert_eq!(virtual_devices_listed(&mut session), 0);
    session.run(r#"assert(#keys == 2 and not keys[2].pressed and keys[2].key == "Shift_L") assert(#wm.input.seats:default().keyboard.pressed:to_list() == 0)"#);
    let events = keyboard_events(&app);
    assert_eq!(events[events.len() - 2..], ["Keymap", "Modifiers"], "{events:?}");
}

#[test]
fn a_virtual_keyboard_follows_set_seat_and_leaves_the_seats_layout_alone() {
    let mut session = Session::start("virtual-seat");
    session.run(r#"wm.input:on("new_device", function(device) device:set_seat("remote") end)"#);
    let mut client = session.server.connect();
    let keyboard = virtual_keyboard(&mut client);
    client.roundtrip(&mut session.server).unwrap();
    session.run(RECORD_KEYS);
    tap(&keyboard, EVDEV_Y);
    client.roundtrip(&mut session.server).unwrap();
    session.run(r#"assert(wm.input.devices[2].seat.name == "remote" and keys[1].key == "z")"#);
}

#[test]
fn a_key_before_the_keymap_is_a_protocol_error() {
    let mut session = Session::start("virtual-no-keymap");
    let mut client = session.server.connect();
    let manager: wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1 = client.bind();
    let seat: WlSeat = client.bind();
    let keyboard = manager.create_virtual_keyboard(&seat, &client.handle(), Recorded);
    keyboard.key(0, EVDEV_Y, PRESSED);
    let error = client.roundtrip(&mut session.server).unwrap_err();
    assert!(error.contains("protocol error 0 on zwp_virtual_keyboard_v1"), "{error}");
}
