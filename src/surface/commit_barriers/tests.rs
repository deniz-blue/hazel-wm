use std::{thread, time::Duration};

use smithay::{
    desktop::Window,
    output::{Mode, Output},
};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_protocols::wp::{
    commit_timing::v1::client::{wp_commit_timer_v1::WpCommitTimerV1, wp_commit_timing_manager_v1::WpCommitTimingManagerV1},
    fifo::v1::client::{wp_fifo_manager_v1::WpFifoManagerV1, wp_fifo_v1::WpFifoV1},
};

use crate::{
    compositor::headless_session::{HeadlessHazel, Recorded, TestConnection},
    surface::commit_barriers::fifo::LONGEST_WAIT_FOR_A_REFRESH,
};

const FIRST_WIDTH: i32 = 100;
const SOON: Duration = Duration::from_millis(300);

struct PacedApp {
    server: HeadlessHazel,
    client: TestConnection,
    output: Output,
    surface: WlSurface,
    fifo: WpFifoV1,
    timer: WpCommitTimerV1,
}

impl PacedApp {
    fn mapped() -> Self {
        let mut server = HeadlessHazel::start();
        let output = server.add_output("A", 800, 600);
        let mut client = server.connect();
        let surface = client.map_window(&mut server, (FIRST_WIDTH, 100));
        let fifo_manager: WpFifoManagerV1 = client.bind();
        let fifo = fifo_manager.get_fifo(&surface, &client.handle(), Recorded);
        let timing_manager: WpCommitTimingManagerV1 = client.bind();
        let timer = timing_manager.get_timer(&surface, &client.handle(), Recorded);
        Self { server, client, output, surface, fifo, timer }
    }

    fn draw(&mut self, width: i32) {
        self.client.attach_and_commit(&mut self.server, &self.surface, (width, 100));
    }

    fn draw_behind_a_barrier(&mut self) {
        self.fifo.set_barrier();
        self.draw(110);
        self.fifo.wait_barrier();
        self.draw(120);
    }

    fn draw_timed(&mut self, from_now: Duration, width: i32) {
        let target = Duration::from(self.server.hazel.compositor.presentation_clock.now()) + from_now;
        self.timer.set_timestamp((target.as_secs() >> 32) as u32, target.as_secs() as u32, target.subsec_nanos());
        self.draw(width);
    }

    fn window(&self) -> Window {
        self.server.hazel.compositor.windows().next().expect("a window").clone()
    }

    fn applied_width(&self) -> i32 {
        self.window().geometry().size.w
    }

    fn latch(&mut self) {
        let output = self.output.clone();
        self.server.execute(|hazel| hazel.latch_fifo_barriers(&output));
    }

    fn show_latched_frame(&mut self) {
        let output = self.output.clone();
        self.server.execute(|hazel| hazel.release_latched_fifo_barriers(&output));
        self.client.roundtrip(&mut self.server).unwrap();
    }

    fn refresh(&mut self) {
        self.latch();
        self.show_latched_frame();
    }

    fn prepare_a_frame(&mut self) {
        let output = self.output.clone();
        self.server.execute(|hazel| hazel.apply_commits_timed_for_next_refresh(&output));
        self.client.roundtrip(&mut self.server).unwrap();
    }

    fn refresh_once_a_second(&mut self) {
        let mode = Mode { size: (800, 600).into(), refresh: 1_000 };
        self.output.change_current_state(Some(mode), None, None, None);
    }

    fn move_off_screen(&mut self) {
        let window = self.window();
        self.server.hazel.compositor.place_window(&window, (5000, 5000).into());
    }

    fn wait(&mut self, duration: Duration) {
        thread::sleep(duration);
        self.client.roundtrip(&mut self.server).unwrap();
    }
}

#[test]
fn a_commit_waiting_on_a_barrier_is_applied_when_the_next_frame_is_on_screen() {
    let mut app = PacedApp::mapped();
    app.draw_behind_a_barrier();
    assert_eq!(app.applied_width(), 110);
    app.latch();
    assert_eq!(app.applied_width(), 110);
    app.show_latched_frame();
    assert_eq!(app.applied_width(), 120);
}

#[test]
fn a_frame_drawn_before_a_barrier_was_set_does_not_clear_it() {
    let mut app = PacedApp::mapped();
    app.latch();
    app.draw_behind_a_barrier();
    app.show_latched_frame();
    assert_eq!(app.applied_width(), 110);
    app.refresh();
    assert_eq!(app.applied_width(), 120);
}

#[test]
fn queued_commits_are_applied_one_per_refresh() {
    let mut app = PacedApp::mapped();
    for width in [110, 120, 130] {
        app.fifo.set_barrier();
        app.fifo.wait_barrier();
        app.draw(width);
    }
    assert_eq!(app.applied_width(), 110);
    app.refresh();
    assert_eq!(app.applied_width(), 120);
    app.refresh();
    assert_eq!(app.applied_width(), 130);
}

#[test]
fn a_window_off_screen_is_not_paced_by_refreshes_and_still_moves_on() {
    let mut app = PacedApp::mapped();
    app.move_off_screen();
    app.draw_behind_a_barrier();
    app.refresh();
    assert_eq!(app.applied_width(), 110);
    app.wait(LONGEST_WAIT_FOR_A_REFRESH);
    assert_eq!(app.applied_width(), 120);
}

#[test]
fn a_hidden_window_is_not_paced_by_refreshes_and_still_moves_on() {
    let mut app = PacedApp::mapped();
    let window = app.window();
    app.server.execute(|hazel| hazel.set_window_visible(&window, false));
    app.draw_behind_a_barrier();
    app.refresh();
    assert_eq!(app.applied_width(), 110);
    app.wait(LONGEST_WAIT_FOR_A_REFRESH);
    assert_eq!(app.applied_width(), 120);
}

#[test]
fn a_frame_that_is_never_shown_does_not_hold_a_barrier_forever() {
    let mut app = PacedApp::mapped();
    app.draw_behind_a_barrier();
    app.latch();
    app.wait(LONGEST_WAIT_FOR_A_REFRESH);
    assert_eq!(app.applied_width(), 120);
}

#[test]
fn an_app_that_quits_with_a_commit_held_is_forgotten() {
    let mut app = PacedApp::mapped();
    app.draw_behind_a_barrier();
    app.draw_timed(SOON, 130);
    let PacedApp { mut server, client, output, .. } = app;
    drop(client);
    server.turn();
    server.execute(|hazel| {
        hazel.apply_commits_timed_for_next_refresh(&output);
        hazel.latch_fifo_barriers(&output);
        hazel.release_latched_fifo_barriers(&output);
    });
    server.turn();
    assert_eq!(server.hazel.compositor.windows().count(), 0);
}

#[test]
fn a_commit_timed_in_the_past_is_not_held() {
    let mut app = PacedApp::mapped();
    app.draw_timed(Duration::ZERO, 110);
    assert_eq!(app.applied_width(), 110);
}

#[test]
fn a_commit_timed_in_the_future_is_held_until_then() {
    let mut app = PacedApp::mapped();
    app.draw_timed(SOON, 110);
    assert_eq!(app.applied_width(), FIRST_WIDTH);
    app.wait(SOON);
    assert_eq!(app.applied_width(), 110);
}

#[test]
fn a_commit_due_by_the_next_refresh_is_applied_for_that_frame() {
    let mut app = PacedApp::mapped();
    app.refresh_once_a_second();
    app.draw_timed(SOON, 110);
    assert_eq!(app.applied_width(), FIRST_WIDTH);
    app.prepare_a_frame();
    assert_eq!(app.applied_width(), 110);
}

#[test]
fn a_window_off_screen_does_not_get_a_timed_commit_early() {
    let mut app = PacedApp::mapped();
    app.refresh_once_a_second();
    app.move_off_screen();
    app.draw_timed(SOON, 110);
    app.prepare_a_frame();
    assert_eq!(app.applied_width(), FIRST_WIDTH);
}
