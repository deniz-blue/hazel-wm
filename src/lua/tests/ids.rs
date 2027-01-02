use smithay::backend::input::{InputTime, KeyState, Keycode};

use crate::lua::tests::session::{HANDLES, Session};

const REMEMBER_IDS: &str = "wm.data.ids = { window = window().id, layer = layer().id, device = device().id }";

#[test]
fn ids_are_kept_through_a_reload_and_find_their_objects() {
    let mut session = Session::start("ids");
    let _window = session.client_with_window();
    let _layer = session.client_with_layer();
    session.run(HANDLES);
    session.run(REMEMBER_IDS);
    session.reload();
    session.run(HANDLES);
    session.run(
        r"
        local ids = wm.data.ids
        assert(math.type(ids.window) == 'integer' and math.type(ids.layer) == 'integer' and math.type(ids.device) == 'integer')
        assert(window().id == ids.window and layer().id == ids.layer and device().id == ids.device)
        assert(wm.windows:id(ids.window) == window())
        assert(wm.layers:id(ids.layer) == layer())
        assert(wm.input.devices:id(ids.device) == device())
        ",
    );
}

#[test]
fn the_id_of_a_gone_object_finds_nothing_and_is_not_given_out_again() {
    let mut session = Session::start("gone-ids");
    let window = session.client_with_window();
    let layer = session.client_with_layer();
    session.run(HANDLES);
    session.run(REMEMBER_IDS);
    session.run("held = { window = window(), layer = layer(), device = device() }");
    session.server.disconnect(window);
    session.server.disconnect(layer);
    session.server.unplug_keyboard_and_pointer();
    session.turn_until("held.window.data == nil and held.layer.data == nil");
    let _window = session.client_with_window();
    let _layer = session.client_with_layer();
    session.server.plug_in_keyboard_and_pointer();
    session.run(
        r"
        local ids = wm.data.ids
        assert(wm.windows:id(ids.window) == nil and wm.layers:id(ids.layer) == nil and wm.input.devices:id(ids.device) == nil)
        assert(held.window.id == ids.window and held.layer.id == ids.layer and held.device.id == ids.device)
        assert(window().id ~= ids.window and layer().id ~= ids.layer and device().id ~= ids.device)
        assert(held.device ~= device() and held.device.data == nil)
        assert(not pcall(function() return held.device.name end))
        ",
    );
}

#[test]
fn a_key_event_names_the_device_it_came_from() {
    let mut session = Session::start("event-device");
    session.run(r#"wm.input:on("key", function(event) wm.data.from = event.device end)"#);
    session.server.execute(|hazel| {
        let (_, keyboard) = hazel.compositor.get_keyboard_handle("headless").expect("keyboard");
        hazel.press_key(&keyboard, Some("headless".to_owned()), Keycode::new(38), KeyState::Pressed, InputTime::from_millis(0)).expect("key");
    });
    session.run(HANDLES);
    session.run("assert(wm.data.from == device())");
}
