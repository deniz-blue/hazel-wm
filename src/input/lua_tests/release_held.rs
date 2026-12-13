use wayland_client::protocol::wl_seat::WlSeat;

use crate::{
    compositor::{
        Hazel,
        headless_session::{Recorded, TestConnection},
    },
    lua::tests::session::Session,
};

const HOLD_CTRL_ALT_F2_AND_LEFT_BUTTON: &str = r"
local seat = wm.input.seats:default()
seat.keyboard:press(Key.Control_L)
seat.keyboard:press(Key.Alt_L)
seat.keyboard:press(Key.F2)
seat.pointer.position = Point(50, 50)
seat.pointer:press(Button.Left)
";

fn session_with_a_client_holding_inputs(name: &str) -> (Session, TestConnection) {
    let mut session = Session::start(name);
    let mut client = session.server.connect();
    let seat: WlSeat = client.bind();
    seat.get_pointer(&client.handle(), Recorded);
    seat.get_keyboard(&client.handle(), Recorded);
    client.map_window(&mut session.server, (200, 150));
    session.run("local seat = wm.input.seats:default() seat.pointer.position = Point(50, 50) seat.pointer:click(Button.Left)");
    session.run(HOLD_CTRL_ALT_F2_AND_LEFT_BUTTON);
    client.roundtrip(&mut session.server).unwrap();
    client.client.received.clear();
    (session, client)
}

fn count_of(client: &TestConnection, event: &str, state: &str) -> usize {
    client.client.received.iter().filter(|received| received.starts_with(event) && received.contains(state)).count()
}

fn held_keys_and_buttons(session: &mut Session) -> (usize, usize) {
    session.server.execute(|hazel| {
        let seat = hazel.compositor.seats.values().next().expect("seat").clone();
        let keys = seat.get_keyboard().expect("keyboard").pressed_keys().len();
        let buttons = hazel.compositor.pointers.get(&seat.get_pointer().expect("pointer")).map_or(0, |state| state.pressed_buttons.len());
        (keys, buttons)
    })
}

#[test]
fn held_keys_and_buttons_are_released_to_the_client_when_the_session_goes_away() {
    let (mut session, mut client) = session_with_a_client_holding_inputs("release-held");
    assert_eq!(held_keys_and_buttons(&mut session), (3, 1));
    session.server.execute(Hazel::release_held_inputs);
    client.roundtrip(&mut session.server).unwrap();
    assert_eq!(count_of(&client, "wl_keyboard.Key {", "Released"), 3);
    assert_eq!(count_of(&client, "wl_pointer.Button {", "Released"), 1);
    assert_eq!(held_keys_and_buttons(&mut session), (0, 0));
}

const COUNT_RELEASES_IN_LUA: &str = r"
key_releases, button_releases = 0, 0
wm.input:on('key', function(event) if not event.pressed then key_releases = key_releases + 1 end end)
wm.input:on('pointer_button', function(event) if not event.pressed then button_releases = button_releases + 1 end end)
";
const LIBINPUT_RELEASES: &str = "local seat = wm.input.seats:default() seat.keyboard:release(Key.Control_L) seat.keyboard:release(Key.Alt_L) seat.keyboard:release(Key.F2) seat.pointer:release(Button.Left)";

fn assert_released_once_everywhere(session: &mut Session, client: &mut TestConnection) {
    client.roundtrip(&mut session.server).unwrap();
    assert_eq!(count_of(client, "wl_keyboard.Key {", "Released"), 3);
    assert_eq!(count_of(client, "wl_pointer.Button {", "Released"), 1);
    session.run("assert(key_releases == 3, key_releases) assert(button_releases == 1, button_releases)");
    assert_eq!(held_keys_and_buttons(session), (0, 0));
}

#[test]
fn releases_that_libinput_sends_late_for_the_same_inputs_reach_neither_clients_nor_lua_twice() {
    let (mut session, mut client) = session_with_a_client_holding_inputs("release-held-late");
    session.run(COUNT_RELEASES_IN_LUA);
    session.server.execute(Hazel::release_held_inputs);
    session.run(LIBINPUT_RELEASES);
    assert_released_once_everywhere(&mut session, &mut client);
}

#[test]
fn releases_that_libinput_sent_before_the_pause_leave_nothing_to_release_twice() {
    let (mut session, mut client) = session_with_a_client_holding_inputs("release-held-early");
    session.run(COUNT_RELEASES_IN_LUA);
    session.run(LIBINPUT_RELEASES);
    session.server.execute(Hazel::release_held_inputs);
    assert_released_once_everywhere(&mut session, &mut client);
}

#[test]
fn releasing_the_vt_switch_key_does_not_ask_for_another_switch() {
    let (mut session, _client) = session_with_a_client_holding_inputs("release-held-vt");
    assert_eq!(session.server.requested_vt_switches(), [2]);
    session.run("wm.input.seats:default().keyboard:release(Key.F2)");
    session.server.execute(Hazel::release_held_inputs);
    assert_eq!(session.server.requested_vt_switches(), [2]);
}

#[test]
fn nothing_held_releases_nothing() {
    let mut session = Session::start("release-nothing");
    let mut client = session.client_with_window();
    client.client.received.clear();
    session.server.execute(Hazel::release_held_inputs);
    client.roundtrip(&mut session.server).unwrap();
    assert_eq!(
        client.client.received.iter().filter(|received| received.starts_with("wl_keyboard.Key") || received.starts_with("wl_pointer.Button")).count(),
        0
    );
}
