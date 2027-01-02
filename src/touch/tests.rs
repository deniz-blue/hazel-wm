use smithay::{
    backend::input::TouchSlot,
    output::{Output, PhysicalProperties, Subpixel},
    utils::{Logical, Point},
};
use wayland_client::protocol::{wl_compositor::WlCompositor, wl_data_device_manager::WlDataDeviceManager, wl_seat::WlSeat, wl_surface::WlSurface};
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_manager_v1::ExtSessionLockManagerV1;

use super::{TouchState, screen_of_touchscreen};
use crate::compositor::{
    Hazel,
    headless_session::{HeadlessHazel, Recorded, TestConnection},
};

fn with_touchscreen() -> (HeadlessHazel, Output) {
    let mut server = HeadlessHazel::start();
    let output = server.add_output("eDP-1", 800, 600);
    server.plug_in_touchscreen();
    (server, output)
}

fn touches(server: &HeadlessHazel) -> &TouchState {
    let touch = server.hazel.compositor.seats["seat0"].get_touch().expect("a seat with touch");
    &server.hazel.compositor.touches[&touch]
}

fn finger_position(server: &HeadlessHazel, finger: u32) -> Option<Point<f64, Logical>> {
    let slot: TouchSlot = Some(finger).into();
    Some(touches(server).finger(slot)?.position)
}

struct TouchedClient {
    server: HeadlessHazel,
    output: Output,
    client: TestConnection,
    seat: WlSeat,
    window: WlSurface,
}

impl TouchedClient {
    fn with_a_window(size: (i32, i32), position: (i32, i32)) -> Self {
        let (mut server, output) = with_touchscreen();
        let mut client = server.connect();
        let seat: WlSeat = client.bind();
        seat.get_touch(&client.handle(), Recorded);
        let window = client.map_window(&mut server, size);
        run(&mut server, &format!("wm.windows[1].box.position = Point({}, {})", position.0, position.1));
        client.roundtrip(&mut server).unwrap();
        Self { server, output, client, seat, window }
    }

    fn received(&mut self) -> Vec<String> {
        self.client.roundtrip(&mut self.server).unwrap();
        let touches = self.client.client.received.iter().filter_map(|event| event.strip_prefix("wl_touch."));
        touches.map(|event| event.split([' ', '{']).next().unwrap_or(event).to_owned()).collect()
    }

    fn is_asked_for_a_frame(&mut self, surface: &WlSurface) -> bool {
        self.client.client.received.clear();
        surface.frame(&self.client.handle(), Recorded);
        surface.commit();
        self.client.roundtrip(&mut self.server).unwrap();
        let output = self.output.clone();
        self.server.execute(|hazel| hazel.compositor.send_frame_callbacks(&output));
        self.client.roundtrip(&mut self.server).unwrap();
        self.client.has_received("wl_callback.Done")
    }
}

fn run(server: &mut HeadlessHazel, script: &str) {
    let lua = server.hazel.lua.lua.clone();
    server.execute(|_| lua.load(script).exec()).unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn a_seat_offers_touch_only_while_it_has_a_touchscreen() {
    let mut server = HeadlessHazel::start();
    let seat_has_touch = |server: &HeadlessHazel| server.hazel.compositor.seats["seat0"].get_touch().is_some();
    assert!(!seat_has_touch(&server));

    server.plug_in_touchscreen();
    let mut client = server.connect();
    let _seat: WlSeat = client.bind();
    client.roundtrip(&mut server).unwrap();
    assert!(seat_has_touch(&server));
    assert!(client.client.received.iter().any(|event| event.starts_with("wl_seat.Capabilities") && event.contains("Touch")), "{:?}", client.client.received);

    server.unplug_touchscreen();
    assert!(!seat_has_touch(&server));
    assert!(server.hazel.compositor.touches.is_empty());
}

#[test]
fn an_app_is_told_of_a_finger_landing_sliding_and_lifting_in_its_own_coordinates() {
    let mut touched = TouchedClient::with_a_window((400, 300), (100, 50));

    touched.server.put_finger_down(0, 0.25, 0.25);
    touched.server.slide_finger(0, 0.5, 0.5);
    touched.server.lift_finger(0);

    assert_eq!(touched.received(), ["Down", "Frame", "Motion", "Frame", "Up", "Frame"]);
    assert!(touched.client.has_received("x: 100.0, y: 100.0"), "{:?}", touched.client.client.received);
    assert!(touched.client.has_received("x: 300.0, y: 250.0"), "{:?}", touched.client.client.received);
}

#[test]
fn a_finger_focuses_the_window_it_lands_on() {
    let mut touched = TouchedClient::with_a_window((400, 300), (0, 0));
    run(&mut touched.server, "assert(wm.input.seats:default():focused('window') == nil)");

    touched.server.put_finger_down(0, 0.1, 0.1);

    run(&mut touched.server, "assert(wm.input.seats:default():focused('window') == wm.windows[1])");
}

#[test]
fn a_cancelled_touch_reaches_the_app_after_its_frame_has_gone_out() {
    let mut touched = TouchedClient::with_a_window((800, 600), (0, 0));
    touched.server.put_finger_down(0, 0.25, 0.25);
    touched.server.put_finger_down(1, 0.5, 0.5);

    touched.server.cancel_finger(0);
    touched.server.lift_finger(1);

    let received = touched.received();
    assert_eq!(received.last().map(String::as_str), Some("Cancel"), "{received:?}");
    assert_eq!(finger_position(&touched.server, 1), None);
}

#[test]
fn locking_the_session_takes_the_touch_away_from_the_app() {
    let mut touched = TouchedClient::with_a_window((800, 600), (0, 0));
    touched.server.put_finger_down(0, 0.25, 0.25);

    let manager: ExtSessionLockManagerV1 = touched.client.bind();
    let _lock = manager.lock(&touched.client.handle(), Recorded);
    touched.client.roundtrip(&mut touched.server).unwrap();
    touched.server.slide_finger(0, 0.5, 0.5);

    assert_eq!(touched.received().last().map(String::as_str), Some("Cancel"));
}

#[test]
fn leaving_the_terminal_or_unplugging_the_screen_cancels_the_touches_on_it() {
    let leaving: fn(&mut HeadlessHazel) = |server| server.execute(Hazel::release_held_inputs);
    let unplugging: fn(&mut HeadlessHazel) = HeadlessHazel::unplug_touchscreen;
    for interrupt in [leaving, unplugging] {
        let mut touched = TouchedClient::with_a_window((800, 600), (0, 0));
        touched.server.put_finger_down(0, 0.25, 0.25);

        interrupt(&mut touched.server);

        assert_eq!(touched.received().last().map(String::as_str), Some("Cancel"));
    }
}

#[test]
fn a_drag_started_by_a_finger_carries_its_icon_under_that_finger() {
    let mut touched = TouchedClient::with_a_window((800, 600), (0, 0));
    touched.server.put_finger_down(0, 0.25, 0.25);
    touched.client.roundtrip(&mut touched.server).unwrap();
    let compositor: WlCompositor = touched.client.bind();
    let icon = compositor.create_surface(&touched.client.handle(), Recorded);
    icon.attach(Some(&touched.client.shm_buffer((16, 16), 64)), 0, 0);
    let manager: WlDataDeviceManager = touched.client.bind();
    let device = manager.get_data_device(&touched.seat, &touched.client.handle(), Recorded);
    device.start_drag(None, &touched.window, Some(&icon), touched.client.latest_serial("wl_touch.Down"));
    icon.commit();
    touched.client.roundtrip(&mut touched.server).unwrap();

    let icon_position = |server: &HeadlessHazel| touches(server).dragging_finger().map(|(finger, _)| finger.position);
    assert_eq!(icon_position(&touched.server), Some((200.0, 150.0).into()));
    assert!(touched.is_asked_for_a_frame(&icon));
    touched.server.slide_finger(0, 0.5, 0.5);
    assert_eq!(icon_position(&touched.server), Some((400.0, 300.0).into()));

    touched.server.lift_finger(0);
    assert_eq!(icon_position(&touched.server), None);
    assert!(!touched.is_asked_for_a_frame(&icon));
}

#[test]
fn a_touch_lands_where_the_finger_is_on_a_turned_scaled_and_zoomed_screen() {
    let position_on = |prepare: &str| {
        let (mut server, _) = with_touchscreen();
        run(&mut server, prepare);
        server.put_finger_down(0, 0.25, 0.1);
        finger_position(&server, 0).expect("a finger")
    };

    assert_eq!(position_on(""), (200.0, 60.0).into());
    assert_eq!(position_on("wm.outputs:name('eDP-1').scale = 2"), (100.0, 30.0).into());
    assert_eq!(position_on("wm.outputs:name('eDP-1').transform = '90'"), (540.0, 200.0).into());
    assert_eq!(position_on("wm.outputs:name('eDP-1').transform = '180'"), (600.0, 540.0).into());
    assert_eq!(position_on("wm.outputs:name('eDP-1').transform = '270'"), (60.0, 600.0).into());
    assert_eq!(position_on("wm.outputs:name('eDP-1').area = Rect(1000, 2000, 1600, 1200)"), (1400.0, 2120.0).into());
}

#[test]
fn a_touchscreen_belongs_to_the_screen_it_names_then_a_built_in_one_then_the_first() {
    let screen = |name: &str| {
        let physical =
            PhysicalProperties { size: (0, 0).into(), subpixel: Subpixel::Unknown, make: String::new(), model: String::new(), serial_number: String::new() };
        Output::new(name.to_owned(), physical)
    };
    let chosen = |screens: &[Output], named: Option<&str>| screen_of_touchscreen(screens.iter(), None, named).map(Output::name);
    let laptop = [screen("HDMI-A-1"), screen("eDP-1")];
    let desktop = [screen("DP-2"), screen("DP-1")];

    assert_eq!(chosen(&laptop, Some("HDMI-A-1")).as_deref(), Some("HDMI-A-1"));
    assert_eq!(chosen(&laptop, None).as_deref(), Some("eDP-1"));
    assert_eq!(chosen(&laptop, Some("DP-9")).as_deref(), Some("eDP-1"));
    assert_eq!(chosen(&desktop, None).as_deref(), Some("DP-2"));
    assert_eq!(chosen(&[], None), None);
    let set = |set_by_config: &str| screen_of_touchscreen(laptop.iter(), Some(set_by_config), Some("eDP-1")).map(Output::name);
    assert_eq!(set("HDMI-A-1").as_deref(), Some("HDMI-A-1"));
    assert_eq!(set("DP-9").as_deref(), Some("eDP-1"));
}
