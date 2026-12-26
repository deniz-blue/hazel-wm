use wayland_client::protocol::{wl_compositor::WlCompositor, wl_surface::WlSurface};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{KeyboardInteractivity, ZwlrLayerSurfaceV1},
};

use crate::{
    compositor::headless_session::{Recorded, TestConnection},
    lua::tests::session::{HANDLES, Session},
};

const STARTER: &str = include_str!("../../../data/starter.lua");

fn session_with_the_starter_config(name: &str) -> Session {
    let mut session = Session::start(name);
    session.write_config_file("main.lua", STARTER);
    session.reload();
    session.run(HANDLES);
    session
}

fn open_launcher(session: &mut Session) -> (TestConnection, WlSurface, ZwlrLayerSurfaceV1) {
    let mut client = session.server.connect();
    let compositor: WlCompositor = client.bind();
    let shell: ZwlrLayerShellV1 = client.bind();
    let surface = compositor.create_surface(&client.handle(), Recorded);
    let layer = shell.get_layer_surface(&surface, None, Layer::Overlay, "launcher".to_owned(), &client.handle(), Recorded);
    layer.set_size(400, 300);
    layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
    surface.commit();
    client.roundtrip(&mut session.server).expect("configure");
    layer.ack_configure(client.latest_serial("zwlr_layer_surface_v1.Configure"));
    client.attach_and_commit(&mut session.server, &surface, (400, 300));
    (client, surface, layer)
}

#[test]
fn a_launcher_has_the_keyboard_while_it_is_open() {
    let mut session = session_with_the_starter_config("starter-launcher");
    let _application = session.client_with_window();
    session.turn_until("seat():focused('window') ~= nil");

    let (mut launcher, surface, layer) = open_launcher(&mut session);
    session.turn_until("seat():focused('layer') ~= nil");

    layer.destroy();
    surface.destroy();
    launcher.roundtrip(&mut session.server).expect("close");
    session.turn_until("seat():focused('window') ~= nil");
}

#[test]
fn a_window_that_opens_under_a_launcher_gets_the_keyboard_once_it_closes() {
    let mut session = session_with_the_starter_config("starter-launcher-window");
    let (mut launcher, surface, layer) = open_launcher(&mut session);
    session.turn_until("seat():focused('layer') ~= nil");

    let _application = session.client_with_window();
    session.server.turn();
    session.run("assert(seat():focused('layer') ~= nil)");

    layer.destroy();
    surface.destroy();
    launcher.roundtrip(&mut session.server).expect("close");
    session.turn_until("seat():focused('window') ~= nil");
}
