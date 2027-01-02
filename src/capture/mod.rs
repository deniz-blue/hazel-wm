use smithay::{
    output::Output,
    utils::{Physical, Rectangle, Size, Transform},
};
use target::CaptureTarget;

use crate::{
    capture::{image_copy_capture::PendingFrame, screencopy::PendingCopy},
    compositor::state::HazelCompositor,
};

pub mod image_copy_capture;
pub mod lua;
#[cfg(test)]
mod lua_tests;
pub mod screencopy;
pub mod screenshot;
pub mod serving;
pub mod shm;
pub mod source;
pub mod target;
mod unservable;
mod window;
#[cfg(test)]
mod window_tests;

enum Requester {
    Screencopy(PendingCopy),
    ImageCopy(PendingFrame),
}

pub struct CaptureRequest {
    pub target: CaptureTarget,
    pub region: Rectangle<i32, Physical>,
    pub with_cursor: bool,
    requester: Requester,
}

impl From<PendingFrame> for CaptureRequest {
    fn from(pending: PendingFrame) -> Self {
        Self {
            target: pending.target().clone(),
            region: Rectangle::from_size(pending.size()),
            with_cursor: pending.with_cursor(),
            requester: Requester::ImageCopy(pending),
        }
    }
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

    pub fn fail(self) {
        match self.requester {
            Requester::Screencopy(pending) => pending.fail(),
            Requester::ImageCopy(pending) => pending.fail(),
        }
    }
}

impl HazelCompositor {
    pub fn take_capture_requests(&mut self, output: &Output) -> Vec<CaptureRequest> {
        let size = output.current_mode().map(|mode| mode.size).unwrap_or_default();
        let screencopies = self.protocols.screencopy.take_where(|wanted| wanted == output).into_iter().map(|request| CaptureRequest {
            target: request.target,
            region: request.pending.region(),
            with_cursor: request.pending.with_cursor(),
            requester: Requester::Screencopy(request.pending),
        });
        let image_copies = self.protocols.image_capture.take_where(|wanted| wanted == output).into_iter().map(CaptureRequest::from);
        let (current, outdated): (Vec<_>, Vec<_>) = screencopies.chain(image_copies).partition(|request| request.still_matches_output_size(size));
        outdated.into_iter().for_each(CaptureRequest::fail_for_outdated_size);
        current
    }

    pub fn finish_capture(&self, request: CaptureRequest, transform: Transform, size: Size<i32, Physical>) {
        let now = std::time::Duration::from(self.presentation_clock.now());
        match request.requester {
            Requester::Screencopy(pending) => pending.finish(now),
            Requester::ImageCopy(pending) => pending.finish(transform, size, now),
        }
    }
}
