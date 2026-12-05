use std::sync::atomic::{AtomicBool, Ordering};

use smithay::{
    output::Output,
    reexports::{
        wayland_protocols_wlr::screencopy::v1::server::{
            zwlr_screencopy_frame_v1::{self, Flags, ZwlrScreencopyFrameV1},
            zwlr_screencopy_manager_v1::{self, ZwlrScreencopyManagerV1},
        },
        wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, backend::GlobalId, protocol::wl_shm},
    },
    utils::{Physical, Rectangle, Size},
};

use crate::{
    capture::{
        shm::BYTES_PER_PIXEL,
        target::{CaptureTarget, DmabufCaptureSupport, classify_buffer},
    },
    compositor::Hazel,
};

const VERSION: u32 = 3;
const FORMAT: wl_shm::Format = wl_shm::Format::Argb8888;

struct FrameRequest {
    output: Option<Output>,
    region: Rectangle<i32, Physical>,
    with_cursor: bool,
    used: AtomicBool,
}

pub struct PendingCopy {
    frame: ZwlrScreencopyFrameV1,
    output: Output,
    region: Rectangle<i32, Physical>,
    with_cursor: bool,
    with_damage: bool,
}

pub struct ScreencopyRequest {
    pub pending: PendingCopy,
    pub target: CaptureTarget,
}

pub struct ScreencopyState {
    _global: GlobalId,
    pending: Vec<ScreencopyRequest>,
}

impl ScreencopyState {
    pub fn new(display: &DisplayHandle) -> Self {
        Self { _global: display.create_global::<Hazel, ZwlrScreencopyManagerV1, ()>(VERSION, ()), pending: vec![] }
    }

    pub fn take_where(&mut self, is_wanted: impl Fn(&Output) -> bool) -> Vec<ScreencopyRequest> {
        self.pending.extract_if(.., |request| is_wanted(&request.pending.output)).collect()
    }
}

impl PendingCopy {
    pub const fn region(&self) -> Rectangle<i32, Physical> {
        self.region
    }

    pub const fn with_cursor(&self) -> bool {
        self.with_cursor
    }

    pub fn finish(&self, now: std::time::Duration) {
        self.frame.flags(Flags::empty());
        if self.with_damage {
            self.frame.damage(0, 0, self.region.size.w as u32, self.region.size.h as u32);
        }
        let seconds = now.as_secs();
        self.frame.ready((seconds >> 32) as u32, seconds as u32, now.subsec_nanos());
    }

    pub fn fail(&self) {
        self.frame.failed();
    }
}

impl GlobalDispatch<ZwlrScreencopyManagerV1, ()> for Hazel {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, resource: New<ZwlrScreencopyManagerV1>, (): &(), data_init: &mut DataInit<'_, Self>) {
        data_init.init(resource, ());
    }
}

impl Dispatch<ZwlrScreencopyManagerV1, ()> for Hazel {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &ZwlrScreencopyManagerV1,
        request: zwlr_screencopy_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        use zwlr_screencopy_manager_v1::Request;
        let (frame, overlay_cursor, output, logical_region) = match request {
            Request::CaptureOutput { frame, overlay_cursor, output } => (frame, overlay_cursor, output, None),
            Request::CaptureOutputRegion { frame, overlay_cursor, output, x, y, width, height } => (frame, overlay_cursor, output, Some((x, y, width, height))),
            _ => return,
        };
        let Some(output) = Output::from_resource(&output) else {
            data_init.init(frame, unavailable()).failed();
            return;
        };
        let size = output.current_mode().map(|mode| mode.size);
        let region = match (size, logical_region) {
            (Some(size), None) => Some(Rectangle::from_size(size)),
            (Some(size), Some(region)) => physical_region(&output, region, size),
            (None, _) => None,
        };
        match region {
            Some(region) => {
                let data = FrameRequest { output: Some(output.clone()), region, with_cursor: overlay_cursor != 0, used: AtomicBool::new(false) };
                let frame = data_init.init(frame, data);
                announce_buffer(&frame, region.size, state.backend.dmabuf_capture_support(&output));
            }
            None => data_init.init(frame, unavailable()).failed(),
        }
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, FrameRequest> for Hazel {
    fn request(
        state: &mut Self,
        _: &Client,
        frame: &ZwlrScreencopyFrameV1,
        request: zwlr_screencopy_frame_v1::Request,
        data: &FrameRequest,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use zwlr_screencopy_frame_v1::Request;
        let (buffer, with_damage) = match request {
            Request::Copy { buffer } => (buffer, false),
            Request::CopyWithDamage { buffer } => (buffer, true),
            _ => return,
        };
        if data.used.swap(true, Ordering::SeqCst) {
            frame.post_error(zwlr_screencopy_frame_v1::Error::AlreadyUsed, "the frame was already copied");
            return;
        }
        let Some(output) = data.output.clone() else {
            frame.failed();
            return;
        };
        let support = state.backend.dmabuf_capture_support(&output);
        let target = match classify_buffer(&buffer, data.region.size, &[FORMAT], support) {
            Ok(target) => target,
            Err(reason) => {
                frame.post_error(zwlr_screencopy_frame_v1::Error::InvalidBuffer, reason);
                return;
            }
        };
        let pending = PendingCopy { frame: frame.clone(), output, region: data.region, with_cursor: data.with_cursor, with_damage };
        state.compositor.protocols.screencopy.pending.push(ScreencopyRequest { pending, target });
    }

    fn destroyed(state: &mut Self, _: smithay::reexports::wayland_server::backend::ClientId, frame: &ZwlrScreencopyFrameV1, _: &FrameRequest) {
        state.compositor.protocols.screencopy.pending.retain(|request| &request.pending.frame != frame);
    }
}

fn announce_buffer(frame: &ZwlrScreencopyFrameV1, size: Size<i32, Physical>, dmabuf: Option<&DmabufCaptureSupport>) {
    frame.buffer(FORMAT, size.w as u32, size.h as u32, size.w as u32 * BYTES_PER_PIXEL as u32);
    if frame.version() >= 3 {
        for code in dmabuf.map(DmabufCaptureSupport::codes).unwrap_or_default() {
            frame.linux_dmabuf(code as u32, size.w as u32, size.h as u32);
        }
        frame.buffer_done();
    }
}

fn unavailable() -> FrameRequest {
    FrameRequest { output: None, region: Rectangle::default(), with_cursor: false, used: AtomicBool::new(true) }
}

fn physical_region(output: &Output, (x, y, width, height): (i32, i32, i32, i32), size: Size<i32, Physical>) -> Option<Rectangle<i32, Physical>> {
    let scale = output.current_scale().fractional_scale();
    let to_physical = |value: i32| (f64::from(value) * scale).round() as i32;
    if width <= 0 || height <= 0 {
        return None;
    }
    let wanted = Rectangle::<i32, Physical>::new((to_physical(x), to_physical(y)).into(), (to_physical(width), to_physical(height)).into());
    let transform = output.current_transform();
    let shown = transform.transform_size(size);
    let clipped = wanted.intersection(Rectangle::from_size(shown)).filter(|clipped| !clipped.is_empty())?;
    Some(transform.invert().transform_rect_in(clipped, &shown))
}

#[cfg(test)]
mod tests {
    use smithay::{
        output::{Output, PhysicalProperties, Scale, Subpixel},
        utils::Transform,
    };

    use super::*;

    fn output(scale: f64, transform: Transform) -> Output {
        let output = Output::new(
            "test".into(),
            PhysicalProperties { size: (0, 0).into(), subpixel: Subpixel::Unknown, make: String::new(), model: String::new(), serial_number: String::new() },
        );
        output.change_current_state(None, Some(transform), Some(Scale::Fractional(scale)), None);
        output
    }

    fn rect(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Physical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    #[test]
    fn region_is_scaled_to_physical_pixels() {
        let output = output(2.0, Transform::Normal);
        let region = physical_region(&output, (10, 20, 30, 40), (800, 600).into());
        assert_eq!(region, Some(rect(20, 40, 60, 80)));
    }

    #[test]
    fn region_follows_the_output_transform() {
        let output = output(1.0, Transform::Flipped180);
        let region = physical_region(&output, (0, 0, 240, 40), (800, 600).into());
        assert_eq!(region, Some(rect(0, 560, 240, 40)));
    }

    #[test]
    fn region_keeps_its_place_on_a_rotated_output() {
        let region = |transform| physical_region(&output(1.0, transform), (10, 20, 30, 40), (800, 600).into());
        assert_eq!(region(Transform::_90), Some(rect(20, 560, 40, 30)));
        assert_eq!(region(Transform::_270), Some(rect(740, 10, 40, 30)));
    }

    #[test]
    fn region_is_clipped_to_the_output() {
        let output = output(1.0, Transform::Normal);
        let region = physical_region(&output, (700, 500, 300, 300), (800, 600).into());
        assert_eq!(region, Some(rect(700, 500, 100, 100)));
    }

    #[test]
    fn region_outside_the_output_is_rejected() {
        let output = output(1.0, Transform::Normal);
        assert_eq!(physical_region(&output, (900, 0, 10, 10), (800, 600).into()), None);
        assert_eq!(physical_region(&output, (0, 0, 0, 10), (800, 600).into()), None);
    }
}

#[cfg(test)]
mod protocol_tests {
    use wayland_client::protocol::wl_output::WlOutput;
    use wayland_protocols_wlr::screencopy::v1::client::{zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1, zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1};

    use crate::compositor::headless_session::{HeadlessHazel, Recorded, TestConnection};

    fn region_frame(client: &mut TestConnection, (x, y, width, height): (i32, i32, i32, i32)) -> ZwlrScreencopyFrameV1 {
        let output: WlOutput = client.bind();
        let manager: ZwlrScreencopyManagerV1 = client.bind();
        manager.capture_output_region(0, &output, x, y, width, height, &client.handle(), Recorded)
    }

    #[test]
    fn a_copy_remembers_whether_the_cursor_was_asked_for() {
        let mut server = HeadlessHazel::start();
        let output = server.add_output("test", 640, 480);
        let mut client = server.connect();
        let wl_output: WlOutput = client.bind();
        let manager: ZwlrScreencopyManagerV1 = client.bind();
        for overlay_cursor in [0, 1] {
            let frame = manager.capture_output(overlay_cursor, &wl_output, &client.handle(), Recorded);
            let buffer = client.shm_buffer((640, 480), 640 * 4);
            frame.copy(&buffer);
        }
        client.roundtrip(&mut server).unwrap();

        let requests = server.hazel.compositor.take_capture_requests(&output);
        assert_eq!(requests.iter().map(|request| request.with_cursor).collect::<Vec<_>>(), [false, true]);
    }

    #[test]
    fn a_buffer_with_a_huge_stride_is_refused() {
        let mut server = HeadlessHazel::start();
        server.add_output("test", 640, 480);
        let mut client = server.connect();
        let frame = region_frame(&mut client, (0, 0, 640, 480));
        let buffer = client.shm_buffer((1, 1), 1 << 23);
        frame.copy(&buffer);

        let error = client.roundtrip(&mut server).unwrap_err();
        assert!(error.contains("zwlr_screencopy_frame_v1"), "{error}");
    }

    #[test]
    fn a_region_far_outside_a_rotated_output_is_refused() {
        let mut server = HeadlessHazel::start();
        let output = server.add_output("test", 640, 480);
        server.execute(|hazel| hazel.set_output_transform(&output, smithay::utils::Transform::_90));
        let mut client = server.connect();
        region_frame(&mut client, (i32::MIN, i32::MIN, i32::MAX, i32::MAX));

        client.roundtrip(&mut server).unwrap();
        assert!(client.has_received("zwlr_screencopy_frame_v1.Failed"));
    }

    #[test]
    fn a_copy_queued_before_the_output_shrank_is_failed_instead_of_filled() {
        let mut server = HeadlessHazel::start();
        let output = server.add_output("test", 640, 480);
        let mut client = server.connect();
        let frame = region_frame(&mut client, (0, 0, 640, 480));
        let buffer = client.shm_buffer((640, 480), 640 * 4);
        frame.copy(&buffer);
        client.roundtrip(&mut server).unwrap();

        server.execute(|hazel| {
            let mode = smithay::output::Mode { size: (320, 240).into(), refresh: 60_000 };
            hazel.set_output_mode(&output, mode).unwrap();
            assert!(hazel.compositor.take_capture_requests(&output).is_empty());
        });
        client.roundtrip(&mut server).unwrap();
        assert!(client.has_received("zwlr_screencopy_frame_v1.Failed"));
    }
}
