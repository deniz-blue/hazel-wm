use std::time::Duration;

use smithay::{
    backend::drm::{DrmEventMetadata, DrmEventTime, DrmNode},
    desktop::utils::OutputPresentationFeedback,
    output::Output,
    reexports::{calloop::LoopHandle, drm::control::crtc},
    utils::{Clock, Monotonic},
};

use super::{HazelTtyBackend, start_rendering};
use crate::{
    backend::Backend,
    core::{Hazel, presentation::ShownAt},
    output::refresh_interval,
    stall_log,
};

struct FinishedFlip {
    output: Output,
    feedback: Option<OutputPresentationFeedback>,
    next_generation: Option<u64>,
}

impl Hazel {
    pub(super) fn finish_tty_flip(&mut self, node: DrmNode, crtc: crtc::Handle, meta: DrmEventMetadata, handle: &LoopHandle<Self>) {
        let Backend::Udev(tty) = &mut self.backend else { return };
        let Some(flip) = tty.finish_flip(node, crtc, meta) else { return };
        if let Some(feedback) = flip.feedback {
            self.compositor.send_presentation_feedback(feedback, refresh_interval(&flip.output), shown_at(meta.time, meta.sequence));
        }
        self.release_latched_fifo_barriers(&flip.output);
        if let Some(generation) = flip.next_generation {
            start_rendering(handle, node, crtc, generation);
        }
    }
}

impl HazelTtyBackend {
    fn finish_flip(&mut self, node: DrmNode, crtc: crtc::Handle, meta: DrmEventMetadata) -> Option<FinishedFlip> {
        let surface = self.output_devices.get_mut(&node)?.surfaces.get_mut(&crtc)?;
        let feedback = surface.compositor.frame_submitted().ok().flatten();
        let frame = surface.queued_frame.take();
        if let Some(frame) = frame {
            let due = frame.queued_at + refresh_interval(&surface.output);
            stall_log::warn_if_vblank_late(&surface.output, due.elapsed(), time_since(meta.time));
        }
        let next_generation = frame.map(|frame| frame.generation).filter(|generation| *generation == surface.render_generation);
        Some(FinishedFlip { output: surface.output.clone(), feedback, next_generation })
    }
}

fn shown_at(stamp: DrmEventTime, sequence: u32) -> ShownAt {
    match stamp {
        DrmEventTime::Monotonic(monotonic_time) if !monotonic_time.is_zero() => ShownAt::Vblank { monotonic_time, sequence },
        _ => ShownAt::Now,
    }
}

fn time_since(stamp: DrmEventTime) -> Duration {
    match stamp {
        DrmEventTime::Monotonic(stamp) => Duration::from(Clock::<Monotonic>::new().now()).saturating_sub(stamp),
        DrmEventTime::Realtime(stamp) => stamp.elapsed().unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use smithay::backend::drm::DrmEventTime;

    use super::shown_at;
    use crate::core::presentation::ShownAt;

    #[test]
    fn a_monotonic_vblank_stamp_is_passed_on_with_its_sequence() {
        let stamp = Duration::from_secs(40);
        let answer = shown_at(DrmEventTime::Monotonic(stamp), 7);
        assert!(matches!(answer, ShownAt::Vblank { monotonic_time, sequence: 7 } if monotonic_time == stamp));
    }

    #[test]
    fn a_missing_or_wall_clock_vblank_stamp_is_not_passed_on() {
        for stamp in [DrmEventTime::Monotonic(Duration::ZERO), DrmEventTime::Realtime(SystemTime::now())] {
            assert!(matches!(shown_at(stamp, 7), ShownAt::Now));
        }
    }
}
