use std::time::{Duration, Instant};

use smithay::{
    output::Output,
    reexports::calloop::timer::{TimeoutAction, Timer},
};
use tracing::error;

use crate::{
    core::{
        Hazel,
        output::{is_output_drawn, refresh_interval},
        presentation::ShownAt,
    },
    stall_log::{self, Wakeup, Work},
};

fn next_frame_due(previous_due: Instant, now: Instant, interval: Duration) -> Instant {
    (previous_due + interval).max(now)
}

impl Hazel {
    pub fn start_virtual_output_frames(&mut self, output: &Output) {
        let timed = output.clone();
        let inserted = self.compositor.loop_handle.insert_source(Timer::immediate(), move |due, (), state: &mut Self| {
            if !state.compositor.all_outputs.contains(&timed) {
                return TimeoutAction::Drop;
            }
            stall_log::warn_if_late(Wakeup::RedrawTimer(&timed), due.elapsed());
            stall_log::warn_if_slow(Work::OutputRender(&timed), || state.advance_virtual_output_frame(&timed));
            TimeoutAction::ToInstant(next_frame_due(due, Instant::now(), refresh_interval(&timed)))
        });
        if let Err(e) = inserted {
            error!("{} will never be drawn: {e}", output.name());
        }
    }

    fn advance_virtual_output_frame(&mut self, output: &Output) {
        if !is_output_drawn(output) {
            return;
        }
        let is_main = self.main_output().as_ref() == Some(output);
        self.prepare_frame();
        self.release_latched_fifo_barriers(output);
        self.apply_commits_timed_for_next_refresh(output);
        let feedback = self.compositor.take_presentation_feedback(output);
        self.backend.serve_virtual_output_captures(&mut self.compositor, output, is_main);
        self.compositor.send_presentation_feedback(feedback, refresh_interval(output), ShownAt::Now);
        self.latch_fifo_barriers(output);
        self.compositor.send_frame_callbacks(output);
    }
}

#[cfg(test)]
mod tests;
