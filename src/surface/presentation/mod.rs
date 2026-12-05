#[cfg(test)]
mod tests;

use std::time::Duration;

use smithay::{
    desktop::utils::{OutputPresentationFeedback, take_presentation_feedback_surface_tree},
    output::Output,
    reexports::{wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::Kind, wayland_server::protocol::wl_surface::WlSurface},
    utils::{Monotonic, Time},
    wayland::{compositor::SurfaceData, presentation::Refresh},
};

use crate::{compositor::state::HazelCompositor, surface::shown_on_output::ShownOnOutput};

#[derive(Debug, Clone, Copy)]
pub enum ShownAt {
    Vblank { monotonic_time: Duration, sequence: u32 },
    Now,
}

impl HazelCompositor {
    pub fn take_presentation_feedback(&self, output: &Output) -> OutputPresentationFeedback {
        let mut feedback = OutputPresentationFeedback::new(output);
        let this_output = |_: &WlSurface, _: &SurfaceData| Some(output.clone());
        let no_flags = |_: &WlSurface, _: &SurfaceData| Kind::empty();
        self.for_each_shown_on(output, |shown| match shown {
            ShownOnOutput::Window(window) => window.take_presentation_feedback(&mut feedback, this_output, no_flags),
            ShownOnOutput::Layer(layer) => layer.take_presentation_feedback(&mut feedback, this_output, no_flags),
            ShownOnOutput::SurfaceTree(root) => take_presentation_feedback_surface_tree(root, &mut feedback, this_output, no_flags),
        });
        feedback
    }

    pub fn send_presentation_feedback(&mut self, mut feedback: OutputPresentationFeedback, refresh: Duration, shown_at: ShownAt) {
        let (time, sequence, flags) = match shown_at {
            ShownAt::Vblank { monotonic_time, sequence } => {
                (Time::<Monotonic>::from(monotonic_time), u64::from(sequence), Kind::Vsync | Kind::HwClock | Kind::HwCompletion)
            }
            ShownAt::Now => {
                self.presentation_sequence += 1;
                (self.presentation_clock.now(), self.presentation_sequence, Kind::Vsync)
            }
        };
        feedback.presented(time, Refresh::fixed(refresh), sequence, flags);
    }
}
