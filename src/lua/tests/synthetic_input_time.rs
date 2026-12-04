use std::{thread::sleep, time::Duration};

use wayland_client::protocol::wl_seat::WlSeat;
use wayland_protocols::wp::pointer_gestures::zv1::client::zwp_pointer_gestures_v1::ZwpPointerGesturesV1;

use crate::core::headless_session::{Recorded, TestConnection};
use crate::lua::tests::object_data::Session;

const EVERY_SENDER: &str = r#"
local seat = wm.input.seats:default()
seat.pointer:move(Point(50, 50))
seat.pointer:press(Button.Left)
seat.pointer:release(Button.Left)
seat.keyboard:press(Key.a)
seat.keyboard:release(Key.a)
seat.pointer:scroll(0, 1)
seat.pointer:gesture("swipe", "begin", { fingers = 3 })
seat.pointer:gesture("swipe", "update", { delta = Point(5, 0) })
seat.pointer:gesture("swipe", "end")
seat.pointer:grab()
seat.pointer:ungrab()
seat.pointer:move(Point(60, 60))
"#;

fn client_listening_to_input(session: &mut Session) -> TestConnection {
    let mut client = session.server.connect();
    let seat: WlSeat = client.bind();
    let pointer = seat.get_pointer(&client.handle(), Recorded);
    seat.get_keyboard(&client.handle(), Recorded);
    let gestures: ZwpPointerGesturesV1 = client.bind();
    gestures.get_swipe_gesture(&pointer, &client.handle(), Recorded);
    client.map_window(&mut session.server, (200, 150));
    client
}

fn monotonic_millis(session: &Session) -> u32 {
    session.server.hazel.compositor.presentation_clock.now().as_millis()
}

fn times_of(client: &TestConnection, event: &str) -> Vec<u32> {
    let matching = client.client.received.iter().filter(|received| received.starts_with(event));
    let times = matching.filter_map(|received| received.split_once("time: "));
    times.map(|(_, rest)| rest.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap()).collect()
}

#[test]
fn input_sent_from_lua_is_stamped_with_the_monotonic_clock() {
    let mut session = Session::start("input-time");
    let mut client = client_listening_to_input(&mut session);
    let before = monotonic_millis(&session);
    session.run(EVERY_SENDER);
    client.roundtrip(&mut session.server).unwrap();
    let after = monotonic_millis(&session);
    for event in ["wl_pointer.Motion", "wl_pointer.Button", "wl_pointer.Axis", "wl_keyboard.Key", "zwp_pointer_gesture_swipe_v1."] {
        let times = times_of(&client, event);
        assert!(!times.is_empty() && times.iter().all(|time| (before..=after).contains(time)), "{event}: {times:?} outside {before}..={after}");
    }
}

#[test]
fn clicks_and_keys_sent_apart_are_stamped_apart() {
    let mut session = Session::start("input-time-apart");
    let mut client = client_listening_to_input(&mut session);
    session.run("local seat = wm.input.seats:default() seat.pointer:move(Point(50, 50)) seat.pointer:press(Button.Left) seat.keyboard:press(Key.a)");
    sleep(Duration::from_millis(20));
    session.run("local seat = wm.input.seats:default() seat.pointer:release(Button.Left) seat.keyboard:release(Key.a)");
    client.roundtrip(&mut session.server).unwrap();
    for event in ["wl_pointer.Button", "wl_keyboard.Key"] {
        let times = times_of(&client, event);
        assert!(times.len() == 2 && times[0] > 0 && times[1] >= times[0] + 20, "{event}: {times:?}");
    }
}
