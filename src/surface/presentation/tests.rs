use std::time::Duration;

use smithay::{desktop::Window, output::Output};
use wayland_client::protocol::{wl_compositor::WlCompositor, wl_output::WlOutput, wl_surface::WlSurface};
use wayland_protocols::{
    ext::session_lock::v1::client::{ext_session_lock_manager_v1::ExtSessionLockManagerV1, ext_session_lock_surface_v1::ExtSessionLockSurfaceV1},
    wp::presentation_time::client::wp_presentation::WpPresentation,
};

use crate::{
    compositor::headless_session::{HeadlessHazel, Recorded, TestConnection},
    surface::presentation::ShownAt,
};

const REFRESH: Duration = Duration::from_micros(6_944);
const PRESENTED: &str = "wp_presentation_feedback.Presented";
const DISCARDED: &str = "wp_presentation_feedback.Discarded";

struct WatchedApp {
    server: HeadlessHazel,
    client: TestConnection,
    presentation: WpPresentation,
    output: Output,
    surface: WlSurface,
}

impl WatchedApp {
    fn mapped() -> Self {
        let mut server = HeadlessHazel::start();
        let output = server.add_output("A", 800, 600);
        let mut client = server.connect();
        let surface = client.map_window(&mut server, (100, 100));
        let presentation = client.bind();
        Self { server, client, presentation, output, surface }
    }

    fn draw_and_ask(&mut self, surface: &WlSurface, size: (i32, i32)) {
        self.presentation.feedback(surface, &self.client.handle(), Recorded);
        self.client.attach_and_commit(&mut self.server, surface, size);
    }

    fn draw_window_and_ask(&mut self) {
        self.draw_and_ask(&self.surface.clone(), (100, 100));
    }

    fn show_frame_on(&mut self, output: &Output, shown_at: ShownAt) {
        let feedback = self.server.hazel.compositor.take_presentation_feedback(output);
        self.server.execute(|hazel| hazel.compositor.send_presentation_feedback(feedback, REFRESH, shown_at));
        self.client.roundtrip(&mut self.server).unwrap();
    }

    fn show_frame(&mut self) {
        self.show_frame_on(&self.output.clone(), ShownAt::Now);
    }

    fn window(&self) -> Window {
        self.server.hazel.compositor.windows().next().expect("a window").clone()
    }

    fn set_window_visible(&mut self, visible: bool) {
        let window = self.window();
        self.server.execute(|hazel| hazel.set_window_visible(&window, visible));
    }

    fn answers(&self, event: &'static str) -> impl Iterator<Item = &String> {
        self.client.client.received.iter().filter(move |received| received.starts_with(event))
    }

    fn count(&self, event: &'static str) -> usize {
        self.answers(event).count()
    }

    fn first_presented(&self) -> &str {
        self.answers(PRESENTED).next().expect("a presented event")
    }

    fn lock_session(&mut self) -> WlSurface {
        let manager: ExtSessionLockManagerV1 = self.client.bind();
        let lock = manager.lock(&self.client.handle(), Recorded);
        let compositor: WlCompositor = self.client.bind();
        let surface = compositor.create_surface(&self.client.handle(), Recorded);
        let output: WlOutput = self.client.bind();
        let lock_surface: ExtSessionLockSurfaceV1 = lock.get_lock_surface(&surface, &output, &self.client.handle(), Recorded);
        self.client.roundtrip(&mut self.server).unwrap();
        lock_surface.ack_configure(self.client.latest_serial("ext_session_lock_surface_v1.Configure"));
        surface
    }
}

#[test]
fn a_vblank_is_reported_with_the_displays_own_time_and_count() {
    let mut app = WatchedApp::mapped();
    app.draw_window_and_ask();
    assert_eq!(app.count(PRESENTED), 0);
    app.show_frame_on(&app.output.clone(), ShownAt::Vblank { monotonic_time: Duration::new(40, 5), sequence: 7 });
    assert_eq!(app.count(PRESENTED), 1);
    let answer = app.first_presented();
    for part in ["tv_sec_lo: 40,", "tv_nsec: 5,", "refresh: 6944000,", "seq_lo: 7,", "HwClock", "HwCompletion", "Vsync"] {
        assert!(answer.contains(part), "{part} in {answer}");
    }
}

#[test]
fn a_frame_without_a_display_stamp_does_not_claim_a_hardware_clock() {
    let mut app = WatchedApp::mapped();
    app.draw_window_and_ask();
    app.show_frame();
    let answer = app.first_presented();
    assert!(answer.contains("Vsync") && !answer.contains("HwClock"), "{answer}");
}

#[test]
fn a_frame_that_is_dropped_before_the_screen_discards_its_feedback() {
    let mut app = WatchedApp::mapped();
    app.draw_window_and_ask();
    drop(app.server.hazel.compositor.take_presentation_feedback(&app.output));
    app.client.roundtrip(&mut app.server).unwrap();
    assert_eq!(app.count(DISCARDED), 1);
}

#[test]
fn a_hidden_window_is_not_told_it_was_presented() {
    let mut app = WatchedApp::mapped();
    app.set_window_visible(false);
    app.draw_window_and_ask();
    app.show_frame();
    assert_eq!((app.count(PRESENTED), app.count(DISCARDED)), (0, 0));
    app.draw_window_and_ask();
    assert_eq!(app.count(DISCARDED), 1);
    app.set_window_visible(true);
    app.show_frame();
    assert_eq!(app.count(PRESENTED), 1);
}

#[test]
fn only_the_output_showing_a_window_answers_for_it() {
    let mut app = WatchedApp::mapped();
    let elsewhere = app.server.add_output("B", 800, 600);
    app.draw_window_and_ask();
    app.show_frame_on(&elsewhere, ShownAt::Now);
    assert_eq!(app.count(PRESENTED), 0);
    app.show_frame();
    assert_eq!(app.count(PRESENTED), 1);
}

#[test]
fn a_locked_session_answers_the_lock_surface_and_not_the_window_behind_it() {
    let mut app = WatchedApp::mapped();
    let lock_surface = app.lock_session();
    app.draw_window_and_ask();
    app.show_frame();
    assert_eq!(app.count(PRESENTED), 0);
    app.draw_and_ask(&lock_surface, (800, 600));
    app.show_frame();
    assert_eq!(app.count(PRESENTED), 1);
}
