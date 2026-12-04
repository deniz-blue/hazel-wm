use smithay::{
    output::Output,
    utils::{Physical, Rectangle, Size},
};
use target::CaptureTarget;

use crate::core::{
    Hazel,
    handlers::{image_copy_capture::PendingFrame, screencopy::PendingCopy},
};

pub mod shm;
pub mod target;

enum Requester {
    Screencopy(PendingCopy),
    ImageCopy(PendingFrame),
}

pub struct CaptureRequest {
    pub target: CaptureTarget,
    pub region: Rectangle<i32, Physical>,
    requester: Requester,
}

impl CaptureRequest {
    fn still_matches_output_size(&self, size: Size<i32, Physical>) -> bool {
        match self.requester {
            Requester::Screencopy(_) => Rectangle::from_size(size).contains_rect(self.region),
            Requester::ImageCopy(_) => self.region.size == size,
        }
    }

    fn fail_for_outdated_size(self) {
        match self.requester {
            Requester::Screencopy(pending) => pending.fail(),
            Requester::ImageCopy(pending) => pending.fail_for_outdated_size(),
        }
    }
}

impl Hazel {
    pub const fn has_pending_captures(&self) -> bool {
        self.compositor.protocols.screencopy.has_pending() || self.compositor.protocols.image_capture.has_pending()
    }

    pub fn take_capture_requests(&mut self, output: &Output) -> Vec<CaptureRequest> {
        let size = output.current_mode().map(|mode| mode.size).unwrap_or_default();
        let screencopies = self.compositor.protocols.screencopy.take_for_output(output).into_iter().map(|request| CaptureRequest {
            target: request.target,
            region: request.pending.region(),
            requester: Requester::Screencopy(request.pending),
        });
        let image_copies = self.compositor.protocols.image_capture.take_for_output(output).into_iter().map(|pending| CaptureRequest {
            target: pending.target().clone(),
            region: Rectangle::from_size(pending.size()),
            requester: Requester::ImageCopy(pending),
        });
        let (current, outdated): (Vec<_>, Vec<_>) = screencopies.chain(image_copies).partition(|request| request.still_matches_output_size(size));
        outdated.into_iter().for_each(CaptureRequest::fail_for_outdated_size);
        current
    }

    pub fn finish_capture(&mut self, request: CaptureRequest, output: &Output, size: Size<i32, Physical>) {
        let now = std::time::Duration::from(self.compositor.presentation_clock.now());
        match request.requester {
            Requester::Screencopy(pending) => pending.finish(now),
            Requester::ImageCopy(pending) => pending.finish(output, size, now),
        }
    }

    pub fn fail_capture(&mut self, request: CaptureRequest) {
        match request.requester {
            Requester::Screencopy(pending) => pending.fail(),
            Requester::ImageCopy(pending) => pending.fail(),
        }
    }

    pub fn fail_pending_captures(&mut self) {
        let screencopies = self.compositor.protocols.screencopy.take_all();
        let image_copies = self.compositor.protocols.image_capture.take_all();
        for request in screencopies {
            request.pending.fail();
        }
        for pending in image_copies {
            pending.fail();
        }
    }
}
