use crate::{
    input::virtual_devices::lua_tests::{EVDEV_Y, RECORD_KEYS, tap, this_program, virtual_devices_listed, virtual_keyboard, virtual_pointer},
    lua::tests::session::Session,
};

const REFUSED: &str = "protocol error 0 on zwp_virtual_keyboard_manager_v1";

const HOLD: &str = r#"
asked = 0
wm.input:on("virtual_device_request", function(request)
	request:prevent_default()
	asked = asked + 1
	held = request
end)
"#;

#[test]
fn a_held_device_drops_its_events_until_a_timer_allows_it() {
    let mut session = Session::start("virtual-held");
    session.run(RECORD_KEYS);
    session.run(HOLD);
    session.run(r#"wm.input:on("new_device", function(device) made = device.created_by end)"#);
    let mut client = session.server.connect();
    let keyboard = virtual_keyboard(&mut client);
    tap(&keyboard, EVDEV_Y);
    client.roundtrip(&mut session.server).unwrap();
    session.run(&format!(
        r#"
        assert(asked == 1 and made == nil and #keys == 0 and #wm.input.devices:to_list() == 1)
        assert(held.created_by == {program:?} and held.capabilities == Set("keyboard"))
        Timer.after(10, function() held:allow() end)
        "#,
        program = this_program()
    ));
    session.turn_until("made ~= nil");
    session.run("held:allow() held:refuse()");
    assert_eq!(virtual_devices_listed(&mut session), 1);
    tap(&keyboard, EVDEV_Y);
    client.roundtrip(&mut session.server).unwrap();
    session.run("assert(#keys == 2)");
}

#[test]
fn a_refused_keyboard_gets_unauthorized() {
    let mut session = Session::start("virtual-refused");
    session.run(r#"wm.input:on("virtual_device_request", function(request) request:refuse() end)"#);
    let mut client = session.server.connect();
    virtual_keyboard(&mut client);
    let error = client.roundtrip(&mut session.server).unwrap_err();
    assert!(error.contains(REFUSED), "{error}");
    assert_eq!(virtual_devices_listed(&mut session), 0);
}

#[test]
fn a_keyboard_can_be_refused_after_the_handler_returned() {
    let mut session = Session::start("virtual-refused-later");
    session.run(HOLD);
    let mut client = session.server.connect();
    virtual_keyboard(&mut client);
    client.roundtrip(&mut session.server).unwrap();
    session.run("held:refuse() held:allow()");
    let error = client.roundtrip(&mut session.server).unwrap_err();
    assert!(error.contains(REFUSED), "{error}");
    assert_eq!(virtual_devices_listed(&mut session), 0);
}

#[test]
fn a_refused_pointer_stays_connected_and_inert() {
    let mut session = Session::start("virtual-refused-pointer");
    session.run(
        r#"
        wm.input:on("virtual_device_request", function(request) request:refuse() end)
        wm.input:on("pointer_move", function() moved = true end)
        "#,
    );
    let mut client = session.server.connect();
    let pointer = virtual_pointer(&mut client, None);
    pointer.motion(0, 5.0, 5.0);
    pointer.frame();
    client.roundtrip(&mut session.server).unwrap();
    session.run("assert(moved == nil and #wm.input.devices:to_list() == 1)");
}

#[test]
fn answering_after_the_program_left_does_nothing() {
    let mut session = Session::start("virtual-gone");
    session.run(HOLD);
    let mut client = session.server.connect();
    let keyboard = virtual_keyboard(&mut client);
    client.roundtrip(&mut session.server).unwrap();
    drop(keyboard);
    drop(client);
    for _ in 0..20 {
        session.server.turn();
    }
    session.run("held:allow() held:refuse()");
    assert!(session.server.hazel.compositor.virtual_devices.devices.is_empty());
    assert_eq!(virtual_devices_listed(&mut session), 0);
}

#[test]
fn a_waiting_device_is_asked_about_again_after_a_reload_and_an_allowed_one_returns() {
    let mut session = Session::start("virtual-reload");
    session.write_config_file(
        "main.lua",
        r#"
        wm.input:on("virtual_device_request", function(request)
            wm.data.asked = (wm.data.asked or 0) + 1
            if wm.data.asked == 1 then request:prevent_default() end
        end)
        wm.input:on("new_device", function(device)
            if device.created_by then wm.data.made = (wm.data.made or 0) + 1 end
        end)
        "#,
    );
    session.reload();
    let mut client = session.server.connect();
    virtual_keyboard(&mut client);
    client.roundtrip(&mut session.server).unwrap();
    session.run("assert(wm.data.asked == 1 and wm.data.made == nil)");
    session.reload();
    session.run("assert(wm.data.asked == 2 and wm.data.made == 1)");
    session.reload();
    session.run("assert(wm.data.asked == 2 and wm.data.made == 2)");
}
