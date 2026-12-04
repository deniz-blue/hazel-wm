use std::thread;

use wayland_client::protocol::wl_surface::WlSurface;
use wayland_protocols::xdg::shell::client::xdg_surface::XdgSurface;

use crate::core::headless_session::TestConnection;
use crate::core::window::size_configures::UNANSWERED_SIZE_TIMEOUT;
use crate::lua::tests::object_data::{HANDLES, Session};

struct App {
    session: Session,
    client: TestConnection,
    surface: WlSurface,
    shell_surface: XdgSurface,
}

impl App {
    fn mapped(name: &str) -> Self {
        let mut session = Session::start(name);
        let mut client = session.server.connect();
        let (surface, shell_surface, _) = client.map_toplevel(&mut session.server, (200, 150));
        session.run(HANDLES);
        Self { session, client, surface, shell_surface }
    }

    fn run(&mut self, code: &str) {
        self.session.run(code);
        self.client.roundtrip(&mut self.session.server).unwrap();
    }

    fn request_widths(&mut self, widths: &[i32]) {
        for width in widths {
            self.run(&format!("window():request_size(Size({width}, 150))"));
        }
    }

    fn ack_latest(&mut self) {
        self.shell_surface.ack_configure(self.client.latest_serial("xdg_surface.Configure"));
        self.client.roundtrip(&mut self.session.server).unwrap();
    }

    fn draw(&mut self, width: i32) {
        self.client.attach_and_commit(&mut self.session.server, &self.surface, (width, 150));
    }

    fn configures(&self) -> Vec<&str> {
        self.client.client.received.iter().filter_map(|event| event.strip_prefix("xdg_toplevel.Configure { width: ")).collect()
    }

    fn configured_widths(&self) -> Vec<i32> {
        self.configures().iter().filter_map(|configure| configure.split(',').next()?.parse().ok()).collect()
    }
}

#[test]
fn sizes_wanted_before_the_app_commits_are_dropped_for_the_newest_one() {
    let mut app = App::mapped("size-in-flight");
    app.request_widths(&[300, 310, 320, 330]);
    assert_eq!(app.configured_widths(), [0, 300]);
    app.ack_latest();
    assert_eq!(app.configured_widths(), [0, 300]);
    app.draw(300);
    assert_eq!(app.configured_widths(), [0, 300, 330]);
    app.ack_latest();
    app.draw(330);
    app.request_widths(&[340]);
    assert_eq!(app.configured_widths(), [0, 300, 330, 340]);
}

#[test]
fn an_app_that_never_commits_still_gets_the_newest_size_after_the_timeout() {
    let mut app = App::mapped("size-unanswered");
    app.request_widths(&[300, 310, 320]);
    assert_eq!(app.configured_widths(), [0, 300]);
    thread::sleep(UNANSWERED_SIZE_TIMEOUT);
    app.run("");
    assert_eq!(app.configured_widths(), [0, 300, 320]);
    app.request_widths(&[330]);
    assert_eq!(app.configured_widths(), [0, 300, 320]);
}

#[test]
fn a_state_change_goes_out_with_the_newest_size_while_an_earlier_one_is_in_flight() {
    let mut app = App::mapped("size-and-state");
    app.request_widths(&[300, 310]);
    app.run(r#"window().states:set("activated", true)"#);
    assert_eq!(app.configured_widths(), [0, 300, 310]);
    assert!(app.configures().last().unwrap().contains("states: [4, 0, 0, 0]"));
    app.request_widths(&[320]);
    assert_eq!(app.configured_widths(), [0, 300, 310]);
}
