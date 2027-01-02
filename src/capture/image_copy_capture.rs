use std::sync::Mutex;

use smithay::{
    desktop::Window,
    output::Output,
    reexports::{
        wayland_protocols::ext::image_copy_capture::v1::server::{
            ext_image_copy_capture_cursor_session_v1::{self, ExtImageCopyCaptureCursorSessionV1},
            ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1, FailureReason},
            ext_image_copy_capture_manager_v1::{self, ExtImageCopyCaptureManagerV1},
            ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
        },
        wayland_server::{
            Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
            backend::{ClientId, GlobalId},
            protocol::{wl_buffer::WlBuffer, wl_shm},
        },
    },
    utils::{Physical, Size, Transform},
    wayland::image_capture_source::{ImageCaptureSource, OutputCaptureSourceState, ToplevelCaptureSourceState},
};

use crate::{
    capture::{
        source::CaptureSource,
        target::{CaptureTarget, DmabufCaptureSupport, classify_buffer},
    },
    compositor::Hazel,
    locking::LockRecovering,
};

const ACCEPTED_FORMATS: [wl_shm::Format; 2] = [wl_shm::Format::Argb8888, wl_shm::Format::Xrgb8888];

struct SessionData {
    source: Mutex<Option<CaptureSource>>,
    with_cursor: bool,
    size: Mutex<Size<i32, Physical>>,
    has_unfinished_frame: Mutex<bool>,
}

struct FrameData {
    session: ExtImageCopyCaptureSessionV1,
    buffer: Mutex<Option<WlBuffer>>,
    captured: Mutex<bool>,
}

pub struct PendingFrame {
    frame: ExtImageCopyCaptureFrameV1,
    session: ExtImageCopyCaptureSessionV1,
    target: CaptureTarget,
    size: Size<i32, Physical>,
    with_cursor: bool,
}

impl PendingFrame {
    pub fn finish(&self, transform: Transform, size: Size<i32, Physical>, now: std::time::Duration) {
        self.frame.transform(transform.into());
        self.frame.damage(0, 0, size.w, size.h);
        let seconds = now.as_secs();
        self.frame.presentation_time((seconds >> 32) as u32, seconds as u32, now.subsec_nanos());
        self.frame.ready();
        finish_session_frame(&self.session);
    }

    pub fn fail(&self) {
        fail(&self.frame, &self.session, FailureReason::Unknown);
    }

    pub fn fail_for_outdated_size(&self) {
        fail(&self.frame, &self.session, FailureReason::BufferConstraints);
    }

    pub const fn size(&self) -> Size<i32, Physical> {
        self.size
    }

    pub const fn with_cursor(&self) -> bool {
        self.with_cursor
    }

    pub const fn target(&self) -> &CaptureTarget {
        &self.target
    }

    fn source(&self) -> Option<CaptureSource> {
        self.session.data::<SessionData>()?.source()
    }
}

pub struct ImageCaptureState {
    _copy_global: GlobalId,
    pub output_sources: OutputCaptureSourceState,
    pub window_sources: ToplevelCaptureSourceState,
    window_sessions: Vec<ExtImageCopyCaptureSessionV1>,
    pending: Vec<PendingFrame>,
}

impl ImageCaptureState {
    pub fn new(display: &DisplayHandle) -> Self {
        Self {
            _copy_global: display.create_global::<Hazel, ExtImageCopyCaptureManagerV1, ()>(1, ()),
            output_sources: OutputCaptureSourceState::new::<Hazel>(display),
            window_sources: ToplevelCaptureSourceState::new::<Hazel>(display),
            window_sessions: vec![],
            pending: vec![],
        }
    }

    pub fn take_where(&mut self, is_wanted: impl Fn(&Output) -> bool) -> Vec<PendingFrame> {
        self.pending.extract_if(.., |pending| matches!(pending.source(), Some(CaptureSource::Output(output)) if is_wanted(&output))).collect()
    }

    pub fn take_window_frames(&mut self) -> Vec<(Window, PendingFrame)> {
        let frames = self.pending.extract_if(.., |pending| matches!(pending.source(), Some(CaptureSource::Window(_))));
        frames
            .filter_map(|pending| match pending.source() {
                Some(CaptureSource::Window(window)) => Some((window, pending)),
                _ => None,
            })
            .collect()
    }

    pub fn put_back(&mut self, frames: impl IntoIterator<Item = PendingFrame>) {
        self.pending.extend(frames);
    }

    pub fn windows_of_sessions(&self) -> impl Iterator<Item = Window> {
        self.window_sessions.iter().filter_map(|session| match session.data::<SessionData>()?.source() {
            Some(CaptureSource::Window(window)) => Some(window),
            _ => None,
        })
    }

    fn fail_frames_of(&mut self, session: &ExtImageCopyCaptureSessionV1, reason: FailureReason) {
        for pending in self.pending.extract_if(.., |pending| &pending.session == session) {
            fail(&pending.frame, &pending.session, reason);
        }
    }

    fn stop(&mut self, session: &ExtImageCopyCaptureSessionV1) {
        if let Some(data) = session.data::<SessionData>() {
            *data.source.lock_recovering() = None;
        }
        session.stopped();
        self.fail_frames_of(session, FailureReason::Stopped);
        self.window_sessions.retain(|open| open != session);
    }
}

impl Hazel {
    pub fn sync_window_captures(&mut self) {
        for session in self.compositor.protocols.image_capture.window_sessions.clone() {
            let Some(data) = session.data::<SessionData>() else { continue };
            let Some(CaptureSource::Window(window)) = data.source() else { continue };
            let Some(size) = self.compositor.window_capture_size(&window) else {
                self.compositor.protocols.image_capture.stop(&session);
                continue;
            };
            if std::mem::replace(&mut *data.size.lock_recovering(), size) != size {
                announce_constraints(&session, size, self.capture_dmabuf_support(&CaptureSource::Window(window)));
                self.compositor.protocols.image_capture.fail_frames_of(&session, FailureReason::BufferConstraints);
            }
        }
    }

    fn capture_size(&self, source: &CaptureSource) -> Option<Size<i32, Physical>> {
        match source {
            CaptureSource::Output(output) => output.current_mode().map(|mode| mode.size),
            CaptureSource::Window(window) => self.compositor.window_capture_size(window),
        }
    }

    fn capture_dmabuf_support(&self, source: &CaptureSource) -> Option<&DmabufCaptureSupport> {
        match source {
            CaptureSource::Output(output) => self.backend.dmabuf_capture_support(output),
            CaptureSource::Window(_) => self.backend.dmabuf_capture_support(&self.main_output()?),
        }
    }
}

impl GlobalDispatch<ExtImageCopyCaptureManagerV1, ()> for Hazel {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, resource: New<ExtImageCopyCaptureManagerV1>, (): &(), data_init: &mut DataInit<'_, Self>) {
        data_init.init(resource, ());
    }
}

impl Dispatch<ExtImageCopyCaptureManagerV1, ()> for Hazel {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &ExtImageCopyCaptureManagerV1,
        request: ext_image_copy_capture_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        use ext_image_copy_capture_manager_v1::Request;
        match request {
            Request::CreateSession { session, source, options } => {
                let with_cursor = options.into_result().is_ok_and(|options| options.contains(ext_image_copy_capture_manager_v1::Options::PaintCursors));
                let source = ImageCaptureSource::from_resource(&source).and_then(|source| source.user_data().get::<CaptureSource>().cloned());
                match source.and_then(|source| state.capture_size(&source).map(|size| (source, size))) {
                    Some((source, size)) => {
                        let session = data_init.init(session, SessionData::new(source.clone(), with_cursor, size));
                        announce_constraints(&session, size, state.capture_dmabuf_support(&source));
                        if matches!(source, CaptureSource::Window(_)) {
                            state.compositor.protocols.image_capture.window_sessions.push(session);
                        }
                    }
                    None => {
                        data_init.init(session, SessionData::stopped()).stopped();
                    }
                }
            }
            Request::CreatePointerCursorSession { session, .. } => {
                data_init.init(session, ());
            }
            _ => {}
        }
    }
}

impl SessionData {
    fn new(source: CaptureSource, with_cursor: bool, size: Size<i32, Physical>) -> Self {
        Self { source: Mutex::new(Some(source)), with_cursor, size: Mutex::new(size), has_unfinished_frame: Mutex::new(false) }
    }

    fn stopped() -> Self {
        Self { source: Mutex::new(None), with_cursor: false, size: Mutex::new(Size::default()), has_unfinished_frame: Mutex::new(false) }
    }

    fn source(&self) -> Option<CaptureSource> {
        self.source.lock_recovering().clone()
    }
}

impl Dispatch<ExtImageCopyCaptureCursorSessionV1, ()> for Hazel {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ExtImageCopyCaptureCursorSessionV1,
        request: ext_image_copy_capture_cursor_session_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        if let ext_image_copy_capture_cursor_session_v1::Request::GetCaptureSession { session } = request {
            data_init.init(session, SessionData::stopped()).stopped();
        }
    }
}

impl Dispatch<ExtImageCopyCaptureSessionV1, SessionData> for Hazel {
    fn request(
        _: &mut Self,
        _: &Client,
        session: &ExtImageCopyCaptureSessionV1,
        request: ext_image_copy_capture_session_v1::Request,
        data: &SessionData,
        _: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        if let ext_image_copy_capture_session_v1::Request::CreateFrame { frame } = request {
            let mut busy = data.has_unfinished_frame.lock_recovering();
            data_init.init(frame, FrameData { session: session.clone(), buffer: Mutex::new(None), captured: Mutex::new(false) });
            if *busy {
                session.post_error(ext_image_copy_capture_session_v1::Error::DuplicateFrame, "the previous frame is not finished");
                return;
            }
            *busy = true;
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, session: &ExtImageCopyCaptureSessionV1, _: &SessionData) {
        let image_capture = &mut state.compositor.protocols.image_capture;
        image_capture.pending.retain(|pending| &pending.session != session);
        image_capture.window_sessions.retain(|open| open != session);
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, FrameData> for Hazel {
    fn request(
        state: &mut Self,
        _: &Client,
        frame: &ExtImageCopyCaptureFrameV1,
        request: ext_image_copy_capture_frame_v1::Request,
        data: &FrameData,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use ext_image_copy_capture_frame_v1::{Error, Request};
        let mut captured = data.captured.lock_recovering();
        match request {
            Request::AttachBuffer { buffer } => {
                if *captured {
                    frame.post_error(Error::AlreadyCaptured, "the frame was already captured");
                    return;
                }
                *data.buffer.lock_recovering() = Some(buffer);
            }
            Request::Capture => {
                if *captured {
                    frame.post_error(Error::AlreadyCaptured, "the frame was already captured");
                    return;
                }
                let Some(buffer) = data.buffer.lock_recovering().clone() else {
                    frame.post_error(Error::NoBuffer, "capture without an attached buffer");
                    return;
                };
                *captured = true;
                drop(captured);
                state.queue_capture(frame, &data.session, &buffer);
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, frame: &ExtImageCopyCaptureFrameV1, data: &FrameData) {
        let pending = &mut state.compositor.protocols.image_capture.pending;
        let waiting_before = pending.len();
        pending.retain(|pending| &pending.frame != frame);
        if pending.len() < waiting_before || !*data.captured.lock_recovering() {
            finish_session_frame(&data.session);
        }
    }
}

impl Hazel {
    fn queue_capture(&mut self, frame: &ExtImageCopyCaptureFrameV1, session: &ExtImageCopyCaptureSessionV1, buffer: &WlBuffer) {
        let session = session.clone();
        let Some(data) = session.data::<SessionData>() else {
            return;
        };
        let Some(source) = data.source() else {
            fail(frame, &session, FailureReason::Stopped);
            return;
        };
        let current = self.capture_size(&source);
        let announced = *data.size.lock_recovering();
        if current != Some(announced) {
            if let Some(size) = current {
                *data.size.lock_recovering() = size;
                announce_constraints(&session, size, self.capture_dmabuf_support(&source));
            }
            fail(frame, &session, FailureReason::BufferConstraints);
            return;
        }
        let support = self.capture_dmabuf_support(&source);
        let Ok(target) = classify_buffer(buffer, announced, &ACCEPTED_FORMATS, support) else {
            fail(frame, &session, FailureReason::BufferConstraints);
            return;
        };
        let with_cursor = data.with_cursor;
        self.compositor.protocols.image_capture.pending.push(PendingFrame {
            frame: frame.clone(),
            session: session.clone(),
            target,
            size: announced,
            with_cursor,
        });
    }
}

fn announce_constraints(session: &ExtImageCopyCaptureSessionV1, size: Size<i32, Physical>, dmabuf: Option<&DmabufCaptureSupport>) {
    session.buffer_size(size.w as u32, size.h as u32);
    for format in ACCEPTED_FORMATS {
        session.shm_format(format);
    }
    if let Some(support) = dmabuf {
        session.dmabuf_device(support.device.to_ne_bytes().to_vec());
        for code in support.codes() {
            let modifiers = support.modifiers_for(code).into_iter().flat_map(|modifier| u64::from(modifier).to_ne_bytes()).collect();
            session.dmabuf_format(code as u32, modifiers);
        }
    }
    session.done();
}

fn fail(frame: &ExtImageCopyCaptureFrameV1, session: &ExtImageCopyCaptureSessionV1, reason: FailureReason) {
    frame.failed(reason);
    finish_session_frame(session);
}

fn finish_session_frame(session: &ExtImageCopyCaptureSessionV1) {
    if let Some(data) = session.data::<SessionData>() {
        *data.has_unfinished_frame.lock_recovering() = false;
    }
}

#[cfg(test)]
mod protocol_tests {
    use wayland_client::protocol::{wl_output::WlOutput, wl_pointer::WlPointer, wl_seat::WlSeat};
    use wayland_protocols::ext::{
        image_capture_source::v1::client::{
            ext_image_capture_source_v1::ExtImageCaptureSourceV1, ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1,
        },
        image_copy_capture::v1::client::{
            ext_image_copy_capture_cursor_session_v1::ExtImageCopyCaptureCursorSessionV1, ext_image_copy_capture_frame_v1::ExtImageCopyCaptureFrameV1,
            ext_image_copy_capture_manager_v1::ExtImageCopyCaptureManagerV1, ext_image_copy_capture_session_v1::ExtImageCopyCaptureSessionV1,
        },
    };

    use crate::compositor::headless_session::{HeadlessHazel, Recorded, TestConnection};

    fn output_source(client: &mut TestConnection) -> ExtImageCaptureSourceV1 {
        let output: WlOutput = client.bind();
        let sources: ExtOutputImageCaptureSourceManagerV1 = client.bind();
        sources.create_source(&output, &client.handle(), Recorded)
    }

    fn output_session(client: &mut TestConnection) -> ExtImageCopyCaptureSessionV1 {
        use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::Options;
        let source = output_source(client);
        let manager: ExtImageCopyCaptureManagerV1 = client.bind();
        manager.create_session(&source, Options::empty(), &client.handle(), Recorded)
    }

    #[test]
    fn a_session_asked_to_paint_cursors_captures_with_the_cursor() {
        use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::Options;
        let mut server = HeadlessHazel::start();
        let output = server.add_output("test", 640, 480);
        let mut client = server.connect();
        let source = output_source(&mut client);
        let manager: ExtImageCopyCaptureManagerV1 = client.bind();
        for options in [Options::empty(), Options::PaintCursors] {
            let session = manager.create_session(&source, options, &client.handle(), Recorded);
            let frame: ExtImageCopyCaptureFrameV1 = session.create_frame(&client.handle(), Recorded);
            let buffer = client.shm_buffer((640, 480), 640 * 4);
            frame.attach_buffer(&buffer);
            frame.capture();
        }
        client.roundtrip(&mut server).unwrap();

        let requests = server.hazel.compositor.take_capture_requests(&output);
        assert_eq!(requests.iter().map(|request| request.with_cursor).collect::<Vec<_>>(), [false, true]);
    }

    #[test]
    fn asking_a_cursor_session_for_its_capture_session_gets_a_stopped_one() {
        let mut server = HeadlessHazel::start();
        server.add_output("test", 640, 480);
        let mut client = server.connect();
        let source = output_source(&mut client);
        let seat: WlSeat = client.bind();
        let pointer: WlPointer = seat.get_pointer(&client.handle(), Recorded);
        let manager: ExtImageCopyCaptureManagerV1 = client.bind();
        let cursor: ExtImageCopyCaptureCursorSessionV1 = manager.create_pointer_cursor_session(&source, &pointer, &client.handle(), Recorded);
        let _session: ExtImageCopyCaptureSessionV1 = cursor.get_capture_session(&client.handle(), Recorded);

        client.roundtrip(&mut server).unwrap();
        assert!(client.has_received("ext_image_copy_capture_session_v1.Stopped"));
    }

    #[test]
    fn a_frame_destroyed_before_capture_makes_room_for_the_next_one() {
        let mut server = HeadlessHazel::start();
        server.add_output("test", 640, 480);
        let mut client = server.connect();
        let session = output_session(&mut client);
        let abandoned: ExtImageCopyCaptureFrameV1 = session.create_frame(&client.handle(), Recorded);
        abandoned.destroy();
        let _next: ExtImageCopyCaptureFrameV1 = session.create_frame(&client.handle(), Recorded);

        client.roundtrip(&mut server).unwrap();
    }

    #[test]
    fn a_frame_destroyed_while_waiting_for_the_output_makes_room_for_the_next_one() {
        let mut server = HeadlessHazel::start();
        server.add_output("test", 640, 480);
        let mut client = server.connect();
        let session = output_session(&mut client);
        let buffer = client.shm_buffer((640, 480), 640 * 4);
        let abandoned: ExtImageCopyCaptureFrameV1 = session.create_frame(&client.handle(), Recorded);
        abandoned.attach_buffer(&buffer);
        abandoned.capture();
        abandoned.destroy();
        let _next: ExtImageCopyCaptureFrameV1 = session.create_frame(&client.handle(), Recorded);

        client.roundtrip(&mut server).unwrap();
    }

    #[test]
    fn a_frame_queued_before_the_output_was_resized_is_failed_instead_of_filled() {
        let mut server = HeadlessHazel::start();
        let output = server.add_output("test", 640, 480);
        let mut client = server.connect();
        let session = output_session(&mut client);
        let buffer = client.shm_buffer((640, 480), 640 * 4);
        let frame: ExtImageCopyCaptureFrameV1 = session.create_frame(&client.handle(), Recorded);
        frame.attach_buffer(&buffer);
        frame.capture();
        client.roundtrip(&mut server).unwrap();

        server.execute(|hazel| {
            let mode = smithay::output::Mode { size: (800, 600).into(), refresh: 60_000 };
            hazel.set_output_mode(&output, mode).unwrap();
            assert!(hazel.compositor.take_capture_requests(&output).is_empty());
        });
        client.roundtrip(&mut server).unwrap();
        assert!(client.has_received("ext_image_copy_capture_frame_v1.Failed"));
    }
}
