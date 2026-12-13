use wayland_client::protocol::wl_seat::WlSeat;
use wayland_protocols::xdg::shell::client::xdg_toplevel::ResizeEdge;

use crate::compositor::headless_session::Recorded;
use crate::lua::tests::session::{HANDLES, Session};

#[test]
fn a_resize_the_app_asks_for_changes_a_box_whose_size_the_config_had_set() {
    let mut session = Session::start("resize-set-box");
    let mut client = session.server.connect();
    let seat: WlSeat = client.bind();
    seat.get_pointer(&client.handle(), Recorded);
    let (surface, _, toplevel) = client.map_toplevel(&mut session.server, (200, 150));
    session.run(HANDLES);
    session.run(
        r"
        window().box.position = Point(100, 100)
        window().box.size = Size(200, 150)
        seat().pointer.position = Point(290, 240)
        seat().pointer:press(Button.Left)
        ",
    );
    client.roundtrip(&mut session.server).unwrap();
    toplevel.resize(&seat, client.latest_serial("wl_pointer.Button"), ResizeEdge::BottomRight);
    client.roundtrip(&mut session.server).unwrap();
    session.run("seat().pointer.position = Point(330, 270)");
    client.roundtrip(&mut session.server).unwrap();
    assert!(client.has_received("xdg_toplevel.Configure { width: 240, height: 180"));
    client.attach_and_commit(&mut session.server, &surface, (240, 180));
    session.run("local size = window().box.size:now() assert(size.width == 240 and size.height == 180, tostring(size))");
}

#[test]
fn the_app_is_told_it_is_resizing_until_the_release_which_sends_the_last_size_at_once() {
    let mut session = Session::start("resize-state");
    let mut client = session.server.connect();
    let seat: WlSeat = client.bind();
    seat.get_pointer(&client.handle(), Recorded);
    let (_, _, toplevel) = client.map_toplevel(&mut session.server, (200, 150));
    session.run(HANDLES);
    session.run("window().box.position = Point(100, 100) seat().pointer.position = Point(290, 240) seat().pointer:press(Button.Left)");
    client.roundtrip(&mut session.server).unwrap();
    toplevel.resize(&seat, client.latest_serial("wl_pointer.Button"), ResizeEdge::BottomRight);
    client.roundtrip(&mut session.server).unwrap();
    assert!(client.has_received("xdg_toplevel.Configure { width: 0, height: 0, states: [3, 0, 0, 0]"));
    for point in ["Point(300, 250)", "Point(310, 260)"] {
        session.run(&format!("seat().pointer.position = {point}"));
        client.roundtrip(&mut session.server).unwrap();
    }
    assert!(client.has_received("xdg_toplevel.Configure { width: 210, height: 160, states: [3, 0, 0, 0]"));
    assert!(!client.has_received("width: 220, height: 170"));
    session.run("seat().pointer:release(Button.Left)");
    client.roundtrip(&mut session.server).unwrap();
    assert!(client.has_received("xdg_toplevel.Configure { width: 220, height: 170, states: [] }"));
}

#[test]
fn a_resize_starts_from_the_size_the_app_drew_when_an_older_request_differs() {
    let mut session = Session::start("resize-old-request");
    let mut client = session.server.connect();
    let seat: WlSeat = client.bind();
    seat.get_pointer(&client.handle(), Recorded);
    let (_, _, toplevel) = client.map_toplevel(&mut session.server, (200, 150));
    session.run(HANDLES);
    session.run(
        r"
        window().box.position = Point(100, 100)
        window():request_size(Size(80, 60))
        seat().pointer.position = Point(290, 240)
        seat().pointer:press(Button.Left)
        ",
    );
    client.roundtrip(&mut session.server).unwrap();
    toplevel.resize(&seat, client.latest_serial("wl_pointer.Button"), ResizeEdge::BottomRight);
    client.roundtrip(&mut session.server).unwrap();
    assert!(client.has_received("xdg_toplevel.Configure { width: 200, height: 150, states: [3, 0, 0, 0]"));
}
