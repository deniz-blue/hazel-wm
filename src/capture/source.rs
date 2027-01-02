use smithay::{
    desktop::Window,
    output::Output,
    wayland::{
        foreign_toplevel_list::ForeignToplevelHandle,
        image_capture_source::{
            ImageCaptureSource, ImageCaptureSourceHandler, OutputCaptureSourceHandler, OutputCaptureSourceState, ToplevelCaptureSourceHandler,
            ToplevelCaptureSourceState,
        },
    },
};

use crate::compositor::Hazel;

#[derive(Clone)]
pub enum CaptureSource {
    Output(Output),
    Window(Window),
}

impl ImageCaptureSourceHandler for Hazel {}

impl OutputCaptureSourceHandler for Hazel {
    fn output_capture_source_state(&mut self) -> &mut OutputCaptureSourceState {
        &mut self.compositor.protocols.image_capture.output_sources
    }

    fn output_source_created(&mut self, source: ImageCaptureSource, output: &Output) {
        source.user_data().insert_if_missing(|| CaptureSource::Output(output.clone()));
    }
}

impl ToplevelCaptureSourceHandler for Hazel {
    fn toplevel_capture_source_state(&mut self) -> &mut ToplevelCaptureSourceState {
        &mut self.compositor.protocols.image_capture.window_sources
    }

    fn toplevel_source_created(&mut self, source: ImageCaptureSource, toplevel: ForeignToplevelHandle) {
        let listed = self.compositor.listed_toplevels.iter().find(|(_, handle)| handle.matches(&toplevel));
        if let Some((window, _)) = listed {
            source.user_data().insert_if_missing(|| CaptureSource::Window(window.clone()));
        }
    }
}
