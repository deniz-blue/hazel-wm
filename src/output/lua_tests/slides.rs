use std::{thread, time::Duration};

use crate::compositor::{Hazel, headless_session::TestConnection};
use crate::layers::lua_tests::{POPOUT_BODY, top_layer};
use crate::lua::tests::session::{HANDLES, Session};

const SLIDE_MS: u64 = 20;

fn session_with_popout(name: &str, pointer_at: (i32, i32)) -> (Session, TestConnection) {
    let mut session = Session::start(name);
    let mut popout = top_layer(&mut session, POPOUT_BODY, &[(0, 0, 400, 720)]);
    session.run(HANDLES);
    session.run(&format!("seat().pointer.position = Point({}, {})", pointer_at.0, pointer_at.1));
    popout.roundtrip(&mut session.server).expect("pointer");
    popout.client.received.clear();
    (session, popout)
}

fn slide_output_to(session: &mut Session, client: &mut TestConnection, target: (i32, i32)) {
    session.server.execute(Hazel::prepare_frame);
    session.run(&format!("output().area = Animated.tween(Rect({}, {}, 1280, 720), {SLIDE_MS})", target.0, target.1));
    thread::sleep(Duration::from_millis(SLIDE_MS * 2));
    session.server.execute(Hazel::prepare_frame);
    client.roundtrip(&mut session.server).expect("slide");
}

fn assert_pointer_at(session: &mut Session, point: (i32, i32)) {
    session.run(&format!("local at = seat().pointer.position:now() assert(at.x == {} and at.y == {}, tostring(at))", point.0, point.1));
}

#[test]
fn a_panel_sliding_away_from_a_still_pointer_is_left() {
    let (mut session, mut popout) = session_with_popout("slide-away", (500, 100));
    slide_output_to(&mut session, &mut popout, (1280, 0));
    assert_pointer_at(&mut session, (500, 100));
    assert!(popout.has_received("wl_pointer.Leave"), "{:#?}", popout.client.received);
}

#[test]
fn a_panel_sliding_under_a_still_pointer_is_entered_where_the_pointer_is() {
    let (mut session, mut popout) = session_with_popout("slide-under", (100, 100));
    slide_output_to(&mut session, &mut popout, (-400, 0));
    assert_pointer_at(&mut session, (100, 100));
    assert!(popout.has_received("wl_pointer.Enter"), "{:#?}", popout.client.received);
    assert!(popout.has_received("surface_x: 60.0, surface_y: 100.0"), "{:#?}", popout.client.received);
}

#[test]
fn a_plain_area_leaves_the_pointer_where_it_is() {
    let (mut session, mut popout) = session_with_popout("plain-area", (500, 100));
    session.run("output().area = Rect(200, 50, 1280, 720)");
    session.server.execute(Hazel::prepare_frame);
    popout.roundtrip(&mut session.server).expect("move");
    assert_pointer_at(&mut session, (500, 100));
}
