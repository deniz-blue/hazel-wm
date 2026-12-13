use wayland_client::protocol::wl_seat::WlSeat;

use crate::compositor::headless_session::Recorded;
use crate::lua::tests::session::{HANDLES, Session};

const TAP_BOTH_LOCK_KEYS: &str = "seat().keyboard:tap(Key.Caps_Lock) seat().keyboard:tap(Key.Num_Lock)";
const BOTH_LOCKED: &str = "assert(seat().keyboard.locks.caps_lock and seat().keyboard.locks.num_lock)";
const NEITHER_LOCKED: &str = "assert(not seat().keyboard.locks.caps_lock and not seat().keyboard.locks.num_lock)";
const CAPS_AND_NUM_MASK: &str = "mods_locked: 18,";

fn session_with_both_locks_on(name: &str) -> Session {
    let mut session = Session::start(name);
    session.run(HANDLES);
    session.run(TAP_BOTH_LOCK_KEYS);
    session.run(BOTH_LOCKED);
    session
}

#[test]
fn lock_keys_stay_on_through_a_layout_change() {
    let mut session = session_with_both_locks_on("locks-layout");
    let mut client = session.server.connect();
    let seat: WlSeat = client.bind();
    seat.get_keyboard(&client.handle(), Recorded);
    client.map_window(&mut session.server, (200, 150));
    session.run("seat().pointer.position = Point(50, 50) seat().pointer:click(Button.Left)");
    client.roundtrip(&mut session.server).unwrap();
    client.client.received.clear();

    session.run(r#"device().keyboard_layout = device().keyboard_layout == "tr" and "us" or "tr""#);
    session.run(BOTH_LOCKED);
    client.roundtrip(&mut session.server).unwrap();
    let told = client.client.received.iter().rfind(|event| event.starts_with("wl_keyboard.Modifiers")).expect("modifiers");
    assert!(told.contains(CAPS_AND_NUM_MASK), "{told}");

    session.run(TAP_BOTH_LOCK_KEYS);
    session.run(NEITHER_LOCKED);
}

#[test]
fn lock_keys_stay_on_when_the_keyboard_is_unplugged_and_plugged_back_in() {
    let mut session = session_with_both_locks_on("locks-replug");
    session.server.unplug_keyboard_and_pointer();
    session.server.turn();
    session.run("assert(wm.input.seats:default() ~= nil)");

    session.server.plug_in_keyboard_and_pointer();
    session.server.turn();
    session.run(BOTH_LOCKED);

    session.run(TAP_BOTH_LOCK_KEYS);
    session.run(NEITHER_LOCKED);
    session.server.unplug_keyboard_and_pointer();
    session.server.plug_in_keyboard_and_pointer();
    session.server.turn();
    session.run(NEITHER_LOCKED);
}
