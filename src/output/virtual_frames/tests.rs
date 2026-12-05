use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use smithay::{
    desktop::Window,
    output::{Mode, Output},
};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_protocols::wp::{fifo::v1::client::wp_fifo_manager_v1::WpFifoManagerV1, presentation_time::client::wp_presentation::WpPresentation};

use crate::{
    compositor::headless_session::{HeadlessHazel, Recorded, TestConnection},
    output::{check_virtual_output_mode, virtual_frames::next_frame_due},
};

const SEVERAL_FRAMES: Duration = Duration::from_millis(100);

struct TwoOutputs {
    server: HeadlessHazel,
    client: TestConnection,
    laptop: Output,
    television: Output,
    surface: WlSurface,
}

impl TwoOutputs {
    fn with_a_window_on_the_laptop() -> Self {
        let mut server = HeadlessHazel::start();
        let laptop = server.add_output("laptop", 800, 600);
        let television = server.add_output("tv", 800, 600);
        let mut client = server.connect();
        let surface = client.map_window(&mut server, (100, 100));
        Self { server, client, laptop, television, surface }
    }

    fn window(&self) -> Window {
        self.server.hazel.compositor.windows().next().expect("a window").clone()
    }

    fn move_window_to(&mut self, x: i32) {
        let window = self.window();
        self.server.hazel.compositor.place_window(&window, (x, 0).into());
        self.server.turn();
    }

    fn ask_for_a_frame(&mut self) -> Arc<AtomicBool> {
        let drawn = Arc::new(AtomicBool::new(false));
        self.surface.frame(&self.client.handle(), drawn.clone());
        self.surface.commit();
        self.client.roundtrip(&mut self.server).unwrap();
        drawn
    }

    fn hear_from_the_server(&mut self) {
        self.client.roundtrip(&mut self.server).unwrap();
    }

    fn send_frame_callbacks_of(&mut self, output: &Output) {
        self.server.execute(|hazel| hazel.compositor.send_frame_callbacks(output));
        self.hear_from_the_server();
    }

    fn advance_television(&mut self) {
        let television = self.television.clone();
        self.server.execute(|hazel| hazel.advance_virtual_output_frame(&television));
        self.hear_from_the_server();
    }

    fn start_television(&mut self) {
        let television = self.television.clone();
        self.server.execute(|hazel| hazel.start_virtual_output_frames(&television));
    }

    fn wait_several_frames(&mut self) {
        self.server.dispatch_events_for(SEVERAL_FRAMES);
        self.hear_from_the_server();
    }
}

#[test]
fn a_window_is_paced_only_by_the_output_it_is_on() {
    let mut app = TwoOutputs::with_a_window_on_the_laptop();
    let drawn = app.ask_for_a_frame();
    app.advance_television();
    assert!(!drawn.load(Ordering::SeqCst));
    app.send_frame_callbacks_of(&app.laptop.clone());
    assert!(drawn.load(Ordering::SeqCst));

    app.move_window_to(900);
    let drawn = app.ask_for_a_frame();
    app.send_frame_callbacks_of(&app.laptop.clone());
    assert!(!drawn.load(Ordering::SeqCst));
    app.advance_television();
    assert!(drawn.load(Ordering::SeqCst));
}

#[test]
fn a_window_across_two_outputs_is_paced_by_either() {
    let mut app = TwoOutputs::with_a_window_on_the_laptop();
    app.move_window_to(750);
    let drawn = app.ask_for_a_frame();
    app.advance_television();
    assert!(drawn.load(Ordering::SeqCst));
    let drawn = app.ask_for_a_frame();
    app.send_frame_callbacks_of(&app.laptop.clone());
    assert!(drawn.load(Ordering::SeqCst));
}

#[test]
fn a_window_outside_every_output_is_still_paced() {
    let mut app = TwoOutputs::with_a_window_on_the_laptop();
    app.move_window_to(5000);
    let drawn = app.ask_for_a_frame();
    app.advance_television();
    assert!(drawn.load(Ordering::SeqCst));
}

#[test]
fn a_started_virtual_output_draws_frames_by_itself() {
    let mut app = TwoOutputs::with_a_window_on_the_laptop();
    app.move_window_to(900);
    app.start_television();
    for _ in 0..2 {
        let drawn = app.ask_for_a_frame();
        app.wait_several_frames();
        assert!(drawn.load(Ordering::SeqCst));
    }
}

#[test]
fn a_virtual_output_that_is_powered_off_draws_nothing_until_it_is_back() {
    let mut app = TwoOutputs::with_a_window_on_the_laptop();
    app.move_window_to(900);
    app.start_television();
    let television = app.television.clone();
    app.server.execute(|hazel| hazel.set_output_powered(&television, false));
    let drawn = app.ask_for_a_frame();
    app.wait_several_frames();
    assert!(!drawn.load(Ordering::SeqCst));
    app.server.execute(|hazel| hazel.set_output_powered(&television, true));
    app.wait_several_frames();
    assert!(drawn.load(Ordering::SeqCst));
}

#[test]
fn removing_a_started_virtual_output_stops_its_frames() {
    let mut app = TwoOutputs::with_a_window_on_the_laptop();
    app.start_television();
    let television = app.television.clone();
    app.server.execute(|hazel| hazel.remove_virtual_output(&television)).unwrap();
    app.move_window_to(5000);
    let drawn = app.ask_for_a_frame();
    app.wait_several_frames();
    assert!(!drawn.load(Ordering::SeqCst));
}

#[test]
fn a_frame_of_a_virtual_output_reports_its_window_as_presented() {
    let mut app = TwoOutputs::with_a_window_on_the_laptop();
    app.move_window_to(900);
    let presentation: WpPresentation = app.client.bind();
    presentation.feedback(&app.surface, &app.client.handle(), Recorded);
    app.client.attach_and_commit(&mut app.server, &app.surface, (100, 100));
    app.advance_television();
    assert!(app.client.has_received("wp_presentation_feedback.Presented"));
}

#[test]
fn a_commit_waiting_on_a_barrier_is_applied_by_the_next_virtual_frame() {
    let mut app = TwoOutputs::with_a_window_on_the_laptop();
    app.move_window_to(900);
    let manager: WpFifoManagerV1 = app.client.bind();
    let fifo = manager.get_fifo(&app.surface, &app.client.handle(), Recorded);
    fifo.set_barrier();
    app.client.attach_and_commit(&mut app.server, &app.surface, (110, 100));
    fifo.wait_barrier();
    app.client.attach_and_commit(&mut app.server, &app.surface, (120, 100));
    app.advance_television();
    assert_eq!(app.window().geometry().size.w, 110);
    app.advance_television();
    assert_eq!(app.window().geometry().size.w, 120);
}

#[test]
fn a_virtual_output_accepts_only_the_mode_it_has() {
    let app = TwoOutputs::with_a_window_on_the_laptop();
    let mode = |width, refresh| Mode { size: (width, 600).into(), refresh };
    assert!(check_virtual_output_mode(&app.television, mode(800, 60_000)).is_ok());
    assert!(check_virtual_output_mode(&app.television, mode(800, 0)).is_ok());
    assert!(check_virtual_output_mode(&app.television, mode(1024, 60_000)).is_err());
    assert!(check_virtual_output_mode(&app.television, mode(800, 30_000)).is_err());
}

#[test]
fn the_next_frame_is_due_one_interval_later_and_missed_ones_are_not_made_up() {
    let interval = Duration::from_millis(16);
    let due = Instant::now();
    assert_eq!(next_frame_due(due, due + Duration::from_millis(3), interval), due + interval);
    let late = due + Duration::from_millis(500);
    assert_eq!(next_frame_due(due, late, interval), late);
}
