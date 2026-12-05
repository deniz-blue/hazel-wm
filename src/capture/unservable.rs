use smithay::output::{Output, WeakOutput};
use tracing::{debug, error};

use crate::{
    capture::screenshot::ScreenshotRequest,
    core::{Hazel, output::is_output_drawn},
};

impl Hazel {
    pub fn main_output(&self) -> Option<Output> {
        self.backend.window_output().or_else(|| self.compositor.all_outputs.iter().find(|output| is_output_drawn(output))).cloned()
    }

    pub fn fail_unservable_captures(&mut self) {
        let has_main_output = self.main_output().is_some();
        let backend = &self.backend;
        let space = &self.compositor.space;
        let is_unservable = |output: &Output| !backend.can_capture(output, space.outputs().any(|mapped| mapped == output));
        let screencopies = self.compositor.protocols.screencopy.take_where(is_unservable);
        let image_copies = self.compositor.protocols.image_capture.take_where(is_unservable);
        let is_unservable_screenshot = |request: &mut ScreenshotRequest| match &request.output {
            Some(weak) => WeakOutput::upgrade(weak).is_none_or(|output| is_unservable(&output)),
            None => !has_main_output,
        };
        for screenshot in self.compositor.screenshot_requests.extract_if(.., is_unservable_screenshot) {
            error!("Screenshot to {} failed: the output is not being drawn", screenshot.path.display());
        }
        for request in screencopies {
            debug!("capture failed: the output is not being drawn");
            request.pending.fail();
        }
        for pending in image_copies {
            debug!("capture failed: the output is not being drawn");
            pending.fail();
        }
    }
}
