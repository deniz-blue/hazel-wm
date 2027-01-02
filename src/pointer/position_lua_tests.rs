use smithay::backend::input::InputTime;
use std::{thread, time::Duration};

use crate::{
    compositor::Hazel,
    lua::tests::session::{HANDLES, Session},
};

const GLIDE_MS: u64 = 40;

fn session(name: &str) -> Session {
    let mut session = Session::start(name);
    session.run(HANDLES);
    session.run(r#"moves = {} wm.input:on("pointer_move", function(event) moves[#moves + 1] = event.delta end)"#);
    session
}

fn frame_after(session: &mut Session, wait: Duration) {
    thread::sleep(wait);
    session.server.execute(Hazel::prepare_frame);
}

fn assert_pointer_at(session: &mut Session, x: f64, y: f64) {
    session.run(&format!("local at = seat().pointer.position:now() assert(at.x == {x} and at.y == {y}, tostring(at))"));
}

#[test]
fn assigning_a_point_moves_the_pointer_like_a_device() {
    let mut session = session("position-point");
    session.run("seat().pointer.position = Point(40, 30)");
    session.run("seat().pointer.position = Point(100, 60)");
    assert_pointer_at(&mut session, 100.0, 60.0);
    session.run("assert(#moves == 2 and moves[2].x == 60 and moves[2].y == 30)");
}

#[test]
fn a_prevented_move_keeps_the_pointer_where_it_was() {
    let mut session = session("position-prevented");
    session.run(r#"wm.input:on("pointer_move", function(event) event:prevent_default() end)"#);
    session.run("seat().pointer.position = Point(100, 60)");
    assert_pointer_at(&mut session, 0.0, 0.0);
}

#[test]
fn an_animation_moves_the_pointer_each_frame_until_it_settles() {
    let mut session = session("position-glide");
    session.server.execute(Hazel::prepare_frame);
    session.run(&format!("seat().pointer.position = Animated.tween(Point(200, 100), {GLIDE_MS}, 'linear')"));
    assert_pointer_at(&mut session, 0.0, 0.0);
    frame_after(&mut session, Duration::from_millis(GLIDE_MS / 4));
    session.run("local at = seat().pointer.position:now() assert(at.x > 0 and at.x < 200 and at.y == at.x / 2, tostring(at))");
    frame_after(&mut session, Duration::from_millis(GLIDE_MS * 2));
    assert_pointer_at(&mut session, 200.0, 100.0);
    session.run("assert(#moves >= 2)");
    session.run("moves = {}");
    frame_after(&mut session, Duration::from_millis(GLIDE_MS));
    session.run("assert(#moves == 0)");
}

#[test]
fn an_animation_starts_from_where_the_pointer_is() {
    let mut session = session("position-from");
    session.run("seat().pointer.position = Point(500, 300)");
    session.server.execute(Hazel::prepare_frame);
    session.run(&format!("seat().pointer.position = Animated.tween(Point(500, 300), {GLIDE_MS})"));
    frame_after(&mut session, Duration::from_millis(GLIDE_MS / 2));
    assert_pointer_at(&mut session, 500.0, 300.0);
}

#[test]
fn a_new_assignment_replaces_a_running_animation() {
    let mut session = session("position-replaced");
    session.run("seat().pointer.position = Animated.tween(Point(200, 100), 10000)");
    session.run("seat().pointer.position = Point(7, 8)");
    frame_after(&mut session, Duration::from_millis(20));
    assert_pointer_at(&mut session, 7.0, 8.0);
}

#[test]
fn device_motion_replaces_a_running_animation() {
    let mut session = session("position-device");
    session.run("seat().pointer.position = Animated.tween(Point(200, 100), 10000)");
    session.server.execute(|hazel| {
        let pointer = hazel.compositor.seats.values().next().and_then(|seat| seat.get_pointer()).expect("pointer");
        hazel.move_pointer_by(&pointer, Some("test".into()), (3.0, 4.0).into(), (3.0, 4.0).into(), InputTime::from_millis(0)).expect("move");
    });
    frame_after(&mut session, Duration::from_millis(20));
    assert_pointer_at(&mut session, 3.0, 4.0);
}

#[test]
fn a_reload_keeps_a_running_animation() {
    let mut session = session("position-reload");
    session.server.execute(Hazel::prepare_frame);
    session.run(&format!("seat().pointer.position = Animated.tween(Point(200, 100), {GLIDE_MS})"));
    session.reload();
    frame_after(&mut session, Duration::from_millis(GLIDE_MS * 2));
    session.run(HANDLES);
    assert_pointer_at(&mut session, 200.0, 100.0);
}

#[test]
fn a_pointer_and_an_area_given_the_same_animation_stay_in_step() {
    let mut session = session("position-with-area");
    session.run("seat().pointer.position = Point(300, 200)");
    session.server.execute(Hazel::prepare_frame);
    session.run("output().area = Animated.spring(Rect(-400, -300, 1280, 720)) seat().pointer.position = Animated.spring(Point(-100, -100))");
    for _ in 0..4 {
        frame_after(&mut session, Duration::from_millis(15));
        session.run(
            r"
            local area, at = output().area:now(), seat().pointer.position:now()
            assert(math.abs((at.x - area.x) - 300) < 1e-6 and math.abs((at.y - area.y) - 200) < 1e-6, tostring(at) .. tostring(area))
            ",
        );
    }
}

#[test]
fn reading_the_position_gives_an_animated_heading_where_the_animation_ends() {
    let mut session = session("position-read");
    session.run("seat().pointer.position = Point(40, 30)");
    session.run("local at = seat().pointer.position assert(at().x == 40 and at().y == 30 and at:now().x == 40 and at:settled())");
    session.server.execute(Hazel::prepare_frame);
    session.run("seat().pointer.position = Animated.tween(Point(200, 100), 10000)");
    frame_after(&mut session, Duration::from_millis(20));
    session.run("local at = seat().pointer.position assert(at().x == 200 and at().y == 100 and at:now().x < 200 and not at:settled())");
}

#[test]
fn a_handler_can_assign_the_position_it_was_fired_for() {
    let mut session = session("position-reentrant");
    session.run(
        r#"wm.input:on("pointer_move", function(event)
            if event.position.x > 100 then
                event:prevent_default()
                event.pointer.position = Point(100, event.position.y)
            end
        end)"#,
    );
    session.run("seat().pointer.position = Point(500, 60)");
    assert_pointer_at(&mut session, 100.0, 60.0);
}

#[test]
fn a_handler_can_assign_the_position_during_an_animation_step() {
    let mut session = session("position-reentrant-step");
    session.run(
        r#"wm.input:on("pointer_move", function(event) if event.position.x ~= 7 then event:prevent_default() event.pointer.position = Point(7, 8) end end)"#,
    );
    session.server.execute(Hazel::prepare_frame);
    session.run("seat().pointer.position = Animated.tween(Point(200, 100), 10000)");
    frame_after(&mut session, Duration::from_millis(20));
    assert_pointer_at(&mut session, 7.0, 8.0);
}
