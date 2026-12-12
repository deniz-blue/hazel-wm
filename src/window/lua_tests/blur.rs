use crate::lua::tests::session::{HANDLES, Session};

fn advance_frame_clock(session: &mut Session, ms: f64) {
    session.server.execute(|hazel| hazel.compositor.frame_clock.advance_to(hazel.compositor.frame_clock.now_ms() + ms));
}

fn drawn_blur_radius(session: &mut Session) -> f64 {
    session.server.execute(|hazel| hazel.compositor.drawn_blur_radius(&hazel.compositor.all_windows()[0]))
}

fn window_still_animating(session: &mut Session) -> bool {
    session.server.execute(|hazel| {
        let window = hazel.compositor.all_windows()[0].clone();
        !crate::window::properties::window_properties(&window).borrow().settled(hazel.compositor.frame_clock.now_ms())
    })
}

#[test]
fn a_window_blur_radius_is_nil_and_follows_the_wm_until_the_config_sets_it() {
    let mut session = Session::start("blur-radius-follows");
    let _client = session.client_with_window();
    session.run(HANDLES);
    session.run("assert(window().box.blur_radius == nil) wm.blur_radius = 10");
    assert_eq!(drawn_blur_radius(&mut session), 10.0);
    session.run("window().box.blur_radius = 48 assert(window().box.blur_radius.target == 48)");
    assert_eq!(drawn_blur_radius(&mut session), 48.0);
    session.run("wm.blur_radius = 30");
    assert_eq!(drawn_blur_radius(&mut session), 48.0);
}

#[test]
fn a_blur_radius_set_from_nil_animates_from_what_the_window_was_drawing() {
    let mut session = Session::start("blur-radius-from-nil");
    let _client = session.client_with_window();
    session.run(HANDLES);
    session.run(r#"window().box.blur_radius = Animated.tween(48, 100, "linear")"#);
    assert_eq!(drawn_blur_radius(&mut session), 24.0);
    advance_frame_clock(&mut session, 50.0);
    assert_eq!(drawn_blur_radius(&mut session), 36.0);
    session.run("assert(window().box.blur_radius:now() == 36) assert(not window().box.blur_radius:settled())");
    assert!(window_still_animating(&mut session));
    advance_frame_clock(&mut session, 50.0);
    assert_eq!(drawn_blur_radius(&mut session), 48.0);
    assert!(!window_still_animating(&mut session));
}

#[test]
fn a_blur_radius_set_back_to_nil_animates_to_the_wm_radius_and_then_follows_it() {
    let mut session = Session::start("blur-radius-to-nil");
    let _client = session.client_with_window();
    session.run(HANDLES);
    session.run("window().box.blur_radius = 96 window().box.blur_radius = nil assert(window().box.blur_radius == nil)");
    assert_eq!(drawn_blur_radius(&mut session), 96.0);
    advance_frame_clock(&mut session, 50.0);
    let partway = drawn_blur_radius(&mut session);
    assert!(partway < 96.0 && partway > 24.0, "{partway}");
    assert!(window_still_animating(&mut session));
    advance_frame_clock(&mut session, 5000.0);
    assert!(!window_still_animating(&mut session));
    assert_eq!(drawn_blur_radius(&mut session), 24.0);
    session.run("wm.blur_radius = 60");
    assert_eq!(drawn_blur_radius(&mut session), 60.0);
}

#[test]
fn a_window_blur_radius_outside_zero_to_the_largest_is_refused() {
    let mut session = Session::start("blur-radius-range");
    let _client = session.client_with_window();
    session.run(HANDLES);
    let error = session.evaluate("window().box.blur_radius = 500").unwrap_err().to_string();
    assert!(error.contains("box.blur_radius must be between 0 and 192, got 500"), "{error}");
    let error = session.evaluate("window().box.blur_radius = Animated.tween(-1, 100)").unwrap_err().to_string();
    assert!(error.contains("box.blur_radius must be between 0 and 192, got -1"), "{error}");
    session.run("assert(window().box.blur_radius == nil)");
}

#[test]
fn blur_behind_the_whole_window_is_off_until_the_config_turns_it_on() {
    let mut session = Session::start("blur-whole-window");
    let _client = session.client_with_window();
    session.run(HANDLES);
    session.run("assert(window().box.blur == false) window().box.blur = true assert(window().box.blur == true)");
}
