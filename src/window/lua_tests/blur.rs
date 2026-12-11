use smithay::wayland::{background_effect::BackgroundEffectSurfaceCachedState, compositor::with_states, seat::WaylandFocus};
use wayland_client::protocol::{wl_compositor::WlCompositor, wl_surface::WlSurface};
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1;

use crate::compositor::headless_session::{Recorded, TestConnection};
use crate::lua::tests::session::{HANDLES, Session};

const COUNT_REQUESTS: &str = r#"wm.data.asked = 0 window():on("blur_request", function(request) wm.data.asked = wm.data.asked + 1 end)"#;

fn ask_for_blur(session: &mut Session, client: &mut TestConnection, surface: &WlSurface) {
    let compositor: WlCompositor = client.bind();
    let manager: ExtBackgroundEffectManagerV1 = client.bind();
    let region = compositor.create_region(&client.handle(), Recorded);
    region.add(0, 0, 200, 150);
    manager.get_background_effect(surface, &client.handle(), Recorded).set_blur_region(Some(&region));
    surface.commit();
    client.roundtrip(&mut session.server).unwrap();
}

fn blur_region_kept(session: &mut Session) -> bool {
    session.server.execute(|hazel| {
        let surface = hazel.compositor.all_windows()[0].wl_surface().expect("a mapped window").into_owned();
        with_states(&surface, |states| states.cached_state.get::<BackgroundEffectSurfaceCachedState>().current().blur_region.is_some())
    })
}

#[test]
fn an_app_asking_for_blur_is_told_to_the_config_and_gets_it() {
    let mut session = Session::start("blur-asked");
    let mut client = session.server.connect();
    let surface = client.map_window(&mut session.server, (200, 150));
    session.run(HANDLES);
    session.run(COUNT_REQUESTS);
    ask_for_blur(&mut session, &mut client, &surface);
    session.run("assert(wm.data.asked == 1, wm.data.asked)");
    assert!(blur_region_kept(&mut session));
}

#[test]
fn a_blur_request_whose_default_is_prevented_leaves_no_blur_region() {
    let mut session = Session::start("blur-refused");
    let mut client = session.server.connect();
    let surface = client.map_window(&mut session.server, (200, 150));
    session.run(HANDLES);
    session.run(r#"window():on("blur_request", function(request, window) assert(request.window == window) request:prevent_default() end)"#);
    ask_for_blur(&mut session, &mut client, &surface);
    assert!(!blur_region_kept(&mut session));
}

#[test]
fn a_window_blur_radius_overrides_the_global_one_within_its_range() {
    let mut session = Session::start("blur-radius");
    let _client = session.client_with_window();
    session.run(HANDLES);
    session.run("assert(window().box.blur_radius == nil) window().box.blur_radius = 48 assert(window().box.blur_radius == 48)");
    session.run("window().box.blur_radius = nil assert(window().box.blur_radius == nil)");
    let error = session.evaluate("window().box.blur_radius = 500").unwrap_err().to_string();
    assert!(error.contains("box.blur_radius must be between 0 and 192, got 500"), "{error}");
}

#[test]
fn blur_behind_the_whole_window_is_off_until_the_config_turns_it_on() {
    let mut session = Session::start("blur-behind");
    let _client = session.client_with_window();
    session.run(HANDLES);
    session.run("assert(window().box.blur_behind == false) window().box.blur_behind = true assert(window().box.blur_behind == true)");
}
