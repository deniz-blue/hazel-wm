use wayland_client::protocol::wl_pointer::{Axis, AxisSource, ButtonState};

use crate::{
    input::virtual_devices::lua_tests::{SUPER_MASK, this_program, virtual_keyboard, virtual_pointer},
    lua::tests::session::Session,
};

const LEFT_BUTTON: u32 = 0x110;

fn two_outputs(name: &str) -> Session {
    let mut session = Session::start(name);
    session.server.add_output("virt-2", 640, 480);
    session.server.turn();
    session
}

#[test]
fn absolute_motion_lands_on_the_named_output() {
    let mut session = two_outputs("virtual-absolute");
    session.run(r#"wm.input:on("pointer_move", function(event) on_output, by = event.output_position, event.device.created_by end)"#);
    let mut client = session.server.connect();
    let pointer = virtual_pointer(&mut client, Some(1));
    pointer.motion_absolute(0, 1, 1, 2, 4);
    pointer.frame();
    client.roundtrip(&mut session.server).unwrap();
    session.run(&format!(
        r#"
        local left = wm.outputs:name("virt-2").area.target
        local position = wm.input.seats:default().pointer.position
        assert(position.x == left.position.x + 320 and position.y == left.position.y + 120, tostring(position))
        assert(on_output.x == 320 and on_output.y == 120 and by == {program:?})
        assert(wm.input.devices[2].name == {program:?} .. " virtual pointer")
        "#,
        program = this_program()
    ));
}

#[test]
fn absolute_motion_without_a_named_output_spans_all_outputs() {
    let mut session = two_outputs("virtual-absolute-all");
    let mut client = session.server.connect();
    let pointer = virtual_pointer(&mut client, None);
    pointer.motion_absolute(0, 3, 1, 4, 2);
    pointer.frame();
    client.roundtrip(&mut session.server).unwrap();
    session.run(
        r#"
        local first, second = wm.outputs:name("virt-1"), wm.outputs:name("virt-2")
        assert(second.area.target.position.x == 1280 and first.area.target.position.x == 0)
        local position = wm.input.seats:default().pointer.position
        assert(position.x == 1440 and position.y == 360, tostring(position))
        "#,
    );
}

#[test]
fn motion_buttons_and_scrolling_go_through_lua_and_held_buttons_end_with_the_device() {
    let mut session = Session::start("virtual-pointer");
    session.run(
        r#"
        seen = {}
        local function record(what) table.insert(seen, what) end
        wm.input:on("pointer_move", function(event) record("move " .. tostring(event.delta)) end)
        wm.input:on("pointer_button", function(event) record((event.pressed and "press " or "release ") .. tostring(event.device.created_by ~= nil)) end)
        wm.input:on("pointer_scroll", function(event)
            record("scroll " .. event.source .. " " .. tostring(event.delta))
        end)
        "#,
    );
    let mut client = session.server.connect();
    let pointer = virtual_pointer(&mut client, None);
    pointer.motion(0, 7.0, 9.0);
    pointer.axis_source(AxisSource::Wheel);
    pointer.axis_discrete(0, Axis::VerticalScroll, 15.0, 1);
    pointer.frame();
    pointer.button(0, LEFT_BUTTON, ButtonState::Pressed);
    pointer.button(0, LEFT_BUTTON, ButtonState::Pressed);
    pointer.frame();
    client.roundtrip(&mut session.server).unwrap();
    pointer.destroy();
    client.roundtrip(&mut session.server).unwrap();
    session.run(
        r#"
        local all = table.concat(seen, ", ")
        assert(all == "move Point { x: 7, y: 9 }, scroll wheel Point { x: 0, y: 15 }, press true, release true", all)
        assert(#wm.input.devices:to_list() == 1)
        "#,
    );
}

#[test]
fn a_held_super_on_a_virtual_keyboard_shows_on_pointer_events() {
    let mut session = Session::start("virtual-super-click");
    session.run(r#"wm.input:on("pointer_button", function(event) held = event.modifiers == Modifiers("super") end)"#);
    let mut client = session.server.connect();
    let keyboard = virtual_keyboard(&mut client);
    keyboard.modifiers(SUPER_MASK, 0, 0, 0);
    let pointer = virtual_pointer(&mut client, None);
    pointer.button(0, LEFT_BUTTON, ButtonState::Pressed);
    client.roundtrip(&mut session.server).unwrap();
    session.run("assert(held)");
}
