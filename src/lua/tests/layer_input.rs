use smithay::output::{Output, PhysicalProperties, Subpixel};
use wayland_client::protocol::{wl_compositor::WlCompositor, wl_seat::WlSeat};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::Anchor,
};

use crate::core::headless_session::{Recorded, TestConnection};
use crate::lua::tests::object_data::{HANDLES, Session};

pub(super) type Area = (i32, i32, i32, i32);

const WHOLE_OUTPUT: Area = (0, 0, 1280, 720);
pub(super) const POPOUT_BODY: Area = (440, 0, 400, 720);
const CARD_ON_POPOUT: Area = (0, 0, 400, 300);

fn client_with_pointer(session: &mut Session) -> TestConnection {
    let mut client = session.server.connect();
    let seat: WlSeat = client.bind();
    seat.get_pointer(&client.handle(), Recorded);
    client
}

pub(super) fn top_layer(session: &mut Session, area: Area, input: &[Area]) -> TestConnection {
    let mut client = client_with_pointer(session);
    let compositor: WlCompositor = client.bind();
    let shell: ZwlrLayerShellV1 = client.bind();
    let surface = compositor.create_surface(&client.handle(), Recorded);
    let layer = shell.get_layer_surface(&surface, None, Layer::Top, "popout".to_owned(), &client.handle(), Recorded);
    let (x, y, width, height) = area;
    layer.set_anchor(Anchor::Top | Anchor::Left);
    layer.set_margin(y, 0, 0, x);
    layer.set_size(width.unsigned_abs(), height.unsigned_abs());
    let region = compositor.create_region(&client.handle(), Recorded);
    for &(x, y, width, height) in input {
        region.add(x, y, width, height);
    }
    surface.set_input_region(Some(&region));
    surface.commit();
    client.roundtrip(&mut session.server).expect("configure");
    layer.ack_configure(client.latest_serial("zwlr_layer_surface_v1.Configure"));
    client.attach_and_commit(&mut session.server, &surface, (width, height));
    client
}

fn window_at(session: &mut Session, position: (i32, i32)) -> TestConnection {
    let mut client = client_with_pointer(session);
    client.map_window(&mut session.server, (200, 150));
    session.run(HANDLES);
    session.run(&format!("window().box.position = Point({}, {})", position.0, position.1));
    client
}

fn click_at(session: &mut Session, point: (i32, i32), clients: &mut [&mut TestConnection]) {
    session.run(HANDLES);
    session.run(&format!("seat().pointer:move(Point({}, {})) seat().pointer:click(Button.Left)", point.0, point.1));
    for client in clients {
        client.roundtrip(&mut session.server).expect("click");
    }
}

fn assert_clicked_at(client: &TestConnection, surface_point: (i32, i32)) {
    let position = format!("surface_x: {}.0, surface_y: {}.0", surface_point.0, surface_point.1);
    assert!(client.has_received(&position), "{position}: {:#?}", client.client.received);
    assert!(client.has_received("wl_pointer.Button"), "{:#?}", client.client.received);
}

fn assert_untouched(client: &TestConnection) {
    assert!(!client.has_received("wl_pointer.Enter"), "{:#?}", client.client.received);
    assert!(!client.has_received("wl_pointer.Button"), "{:#?}", client.client.received);
}

#[test]
fn a_click_where_the_front_layer_takes_no_input_goes_to_the_layer_behind() {
    let mut session = Session::start("layer-input-behind");
    let mut window = window_at(&mut session, (500, 400));
    let mut behind = top_layer(&mut session, WHOLE_OUTPUT, &[WHOLE_OUTPUT]);
    let mut front = top_layer(&mut session, POPOUT_BODY, &[CARD_ON_POPOUT]);
    click_at(&mut session, (550, 450), &mut [&mut window, &mut behind, &mut front]);
    assert_clicked_at(&behind, (550, 450));
    assert_untouched(&front);
    assert_untouched(&window);
}

#[test]
fn a_front_layer_that_takes_input_at_the_point_wins_over_the_layer_behind() {
    let mut session = Session::start("layer-input-front");
    let mut behind = top_layer(&mut session, WHOLE_OUTPUT, &[WHOLE_OUTPUT]);
    let mut front = top_layer(&mut session, POPOUT_BODY, &[CARD_ON_POPOUT]);
    click_at(&mut session, (550, 100), &mut [&mut behind, &mut front]);
    assert_clicked_at(&front, (110, 100));
    assert_untouched(&behind);
}

#[test]
fn a_click_outside_every_layer_input_region_reaches_the_window() {
    let mut session = Session::start("layer-input-window");
    let mut window = window_at(&mut session, (500, 400));
    let mut behind = top_layer(&mut session, WHOLE_OUTPUT, &[(0, 0, 100, 720)]);
    let mut front = top_layer(&mut session, POPOUT_BODY, &[CARD_ON_POPOUT]);
    click_at(&mut session, (550, 450), &mut [&mut window, &mut behind, &mut front]);
    assert_clicked_at(&window, (50, 50));
    assert_untouched(&behind);
    assert_untouched(&front);
}

#[test]
fn an_output_that_is_not_drawn_does_not_hide_the_layers_of_the_outputs_after_it() {
    let mut session = Session::start("layer-input-undrawn");
    let mut layer = top_layer(&mut session, WHOLE_OUTPUT, &[WHOLE_OUTPUT]);
    put_an_output_without_a_mode_first(&mut session);
    click_at(&mut session, (550, 450), &mut [&mut layer]);
    assert_clicked_at(&layer, (550, 450));
}

fn put_an_output_without_a_mode_first(session: &mut Session) {
    let properties =
        PhysicalProperties { size: (0, 0).into(), subpixel: Subpixel::Unknown, make: String::new(), model: String::new(), serial_number: String::new() };
    let undrawn = Output::new("undrawn".to_owned(), properties);
    let space = &mut session.server.hazel.compositor.space;
    let drawn = space.outputs().next().cloned().expect("an output");
    space.unmap_output(&drawn);
    space.map_output(&undrawn, (0, 0));
    space.map_output(&drawn, drawn.current_location());
    assert_eq!(space.outputs().next(), Some(&undrawn));
}
