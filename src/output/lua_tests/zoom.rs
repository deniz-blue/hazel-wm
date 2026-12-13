use std::{thread, time::Duration};

use wayland_client::protocol::{wl_pointer::ButtonState, wl_seat::WlSeat};

use crate::compositor::{Hazel, headless_session::Recorded};
use crate::input::virtual_devices::lua_tests::virtual_pointer;
use crate::layers::lua_tests::{POPOUT_BODY, top_layer};
use crate::lua::tests::session::{HANDLES, Session};

const ZOOMED_OUT: &str = "output().area = Rect(100, 50, 2560, 1440)";
const LEFT_BUTTON: u32 = 0x110;
const ZOOM_MS: u64 = 20;

fn session(name: &str) -> Session {
    let mut session = Session::start(name);
    session.run(HANDLES);
    session.run("function same(got, wanted) assert(tostring(got) == tostring(wanted), tostring(got)) end");
    session
}

#[test]
fn size_is_the_mode_turned_and_scaled() {
    let mut session = session("logical-size");
    session.run("same(output().size, Size(1280, 720)) output().scale = 1.5");
    session.run("same(output().size, Size(854, 480))");
    session.run(r#"output().transform = "90""#);
    session.run("same(output().size, Size(480, 854)) same(output().mode.size, Size(1280, 720))");
    session.run("same(output().area.target, Rect(0, 0, 480, 854))");
}

#[test]
fn an_area_of_another_aspect_is_refused() {
    let mut session = session("area-aspect");
    let error = session.evaluate("output().area = Rect(0, 0, 1280, 721)").unwrap_err().to_string();
    assert!(error.contains("keeps the aspect ratio of its size, 1280x720"), "{error}");
    let error = session.evaluate("output().area = Animated.tween(Rect(0, 0, 100, 100), 10)").unwrap_err().to_string();
    assert!(error.contains("keeps the aspect ratio"), "{error}");
    session.run("same(output().area.target, Rect(0, 0, 1280, 720))");
}

#[test]
fn a_change_of_scale_resets_the_size_of_the_area_and_keeps_its_corner() {
    let mut session = session("area-reset");
    session.run(ZOOMED_OUT);
    session.run("output().scale = 1 same(output().area.target, Rect(100, 50, 2560, 1440))");
    session.run("output().scale = 2");
    session.run("same(output().area.target, Rect(100, 50, 640, 360))");
    session.run("same(output():usable_area(), Rect(100, 50, 640, 360))");
}

#[test]
fn a_screen_point_lands_on_the_canvas_through_a_zoomed_area() {
    let mut session = session("zoomed-absolute");
    session.run(ZOOMED_OUT);
    session.run(r#"wm.input:on("pointer_move", function(event) on_output = event.output_position end)"#);
    let mut client = session.server.connect();
    let pointer = virtual_pointer(&mut client, Some(0));
    pointer.motion_absolute(0, 1, 1, 4, 2);
    pointer.frame();
    client.roundtrip(&mut session.server).unwrap();
    session.run(
        r"
        same(seat().pointer.position, Point(740, 770))
        same(on_output, Point(320, 360))
        assert(wm.outputs:under(Point(2600, 1400))[1] == output() and #wm.outputs:under(Point(50, 40)) == 0)
        ",
    );
}

#[test]
fn relative_motion_keeps_its_speed_on_the_screen() {
    let mut session = session("zoomed-relative");
    session.run(ZOOMED_OUT);
    session.run("seat().pointer.position = Point(500, 400)");
    session.run(r#"wm.input:on("pointer_move", function(event) delta = event.delta end)"#);
    let mut client = session.server.connect();
    let pointer = virtual_pointer(&mut client, None);
    pointer.motion(0, 10.0, 20.0);
    pointer.frame();
    client.roundtrip(&mut session.server).unwrap();
    session.run("same(delta, Point(10, 20))");
    session.run("same(seat().pointer.position, Point(520, 440))");
}

#[test]
fn a_panel_stays_on_the_screen_while_the_canvas_zooms_under_it() {
    let mut session = session("zoomed-panel");
    let mut popout = top_layer(&mut session, POPOUT_BODY, &[(0, 0, 400, 720)]);
    session.run(ZOOMED_OUT);
    session.run("seat().pointer.position = Point(1100, 250)");
    popout.roundtrip(&mut session.server).expect("pointer");
    assert!(popout.has_received("surface_x: 60.0, surface_y: 100.0"), "{:#?}", popout.client.received);
}

#[test]
fn a_button_pressed_on_a_zoomed_output_reaches_the_window_drawn_there() {
    let mut session = session("zoomed-click");
    let mut client = session.client_with_window();
    let seat: WlSeat = client.bind();
    seat.get_pointer(&client.handle(), Recorded);
    session.run(ZOOMED_OUT);
    session.run("window().box.position = Point(700, 750)");
    let mut device = session.server.connect();
    let pointer = virtual_pointer(&mut device, Some(0));
    pointer.motion_absolute(0, 1, 1, 4, 2);
    pointer.button(0, LEFT_BUTTON, ButtonState::Pressed);
    pointer.frame();
    device.roundtrip(&mut session.server).unwrap();
    client.roundtrip(&mut session.server).unwrap();
    assert!(client.has_received("surface_x: 40.0, surface_y: 20.0"), "{:#?}", client.client.received);
}

#[test]
fn a_zoom_that_slides_a_panel_off_a_still_pointer_leaves_it() {
    let mut session = session("zoom-carry");
    let mut popout = top_layer(&mut session, POPOUT_BODY, &[(0, 0, 400, 720)]);
    session.run("seat().pointer.position = Point(500, 200)");
    popout.roundtrip(&mut session.server).expect("pointer");
    popout.client.received.clear();
    session.server.execute(Hazel::prepare_frame);
    session.run(&format!("output().area = Animated.tween(Rect(0, 0, 2560, 1440), {ZOOM_MS})"));
    thread::sleep(Duration::from_millis(ZOOM_MS * 2));
    session.server.execute(Hazel::prepare_frame);
    popout.roundtrip(&mut session.server).expect("zoom");
    assert!(popout.has_received("wl_pointer.Leave"), "{:#?}", popout.client.received);
}
