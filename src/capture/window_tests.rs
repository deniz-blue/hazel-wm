use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use smithay::output::{Output, Scale};
use wayland_client::{Connection, Dispatch, QueueHandle, event_created_child, protocol::wl_surface::WlSurface};
use wayland_protocols::{
    ext::{
        foreign_toplevel_list::v1::client::{
            ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1,
            ext_foreign_toplevel_list_v1::{self, ExtForeignToplevelListV1},
        },
        image_capture_source::v1::client::ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1,
        image_copy_capture::v1::client::{
            ext_image_copy_capture_frame_v1::ExtImageCopyCaptureFrameV1,
            ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
            ext_image_copy_capture_session_v1::ExtImageCopyCaptureSessionV1,
        },
    },
    xdg::shell::client::{xdg_surface::XdgSurface, xdg_toplevel::XdgToplevel},
};

use crate::compositor::headless_session::{HeadlessHazel, Recorded, TestClient, TestConnection};

type ListedHandles = Arc<Mutex<Vec<ExtForeignToplevelHandleV1>>>;

impl Dispatch<ExtForeignToplevelListV1, ListedHandles> for TestClient {
    fn event(
        _: &mut Self,
        _: &ExtForeignToplevelListV1,
        event: ext_foreign_toplevel_list_v1::Event,
        listed: &ListedHandles,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } = event {
            listed.lock().unwrap().push(toplevel);
        }
    }

    event_created_child!(TestClient, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, Recorded),
    ]);
}

struct SharedWindow {
    server: HeadlessHazel,
    output: Output,
    application: TestConnection,
    surface: WlSurface,
    shell_surface: XdgSurface,
    toplevel: XdgToplevel,
    recorder: TestConnection,
    session: Option<ExtImageCopyCaptureSessionV1>,
}

impl SharedWindow {
    fn open() -> Self {
        let mut server = HeadlessHazel::start();
        let output = server.add_output("test", 640, 480);
        let mut application = server.connect();
        let (surface, shell_surface, toplevel) = application.map_toplevel(&mut server, (200, 150));
        let recorder = server.connect();
        Self { server, output, application, surface, shell_surface, toplevel, recorder, session: None }
    }

    fn captured() -> Self {
        let mut window = Self::open();
        window.start_session();
        window
    }

    fn start_session(&mut self) {
        let listed = ListedHandles::default();
        let _list: ExtForeignToplevelListV1 = self.recorder.bind_as(listed.clone());
        self.recorder.roundtrip(&mut self.server).unwrap();
        let handle = listed.lock().unwrap().first().expect("the window is listed").clone();
        let sources: ExtForeignToplevelImageCaptureSourceManagerV1 = self.recorder.bind();
        let source = sources.create_source(&handle, &self.recorder.handle(), Recorded);
        let manager: ExtImageCopyCaptureManagerV1 = self.recorder.bind();
        self.session = Some(manager.create_session(&source, Options::empty(), &self.recorder.handle(), Recorded));
        self.recorder.roundtrip(&mut self.server).unwrap();
    }

    fn ask_for_a_copy(&mut self, size: (i32, i32)) {
        let session = self.session.clone().expect("a session");
        let buffer = self.recorder.shm_buffer(size, size.0 * 4);
        let frame: ExtImageCopyCaptureFrameV1 = session.create_frame(&self.recorder.handle(), Recorded);
        frame.attach_buffer(&buffer);
        frame.capture();
        self.recorder.roundtrip(&mut self.server).unwrap();
    }

    fn waiting_copy_sizes(&mut self) -> Vec<(i32, i32)> {
        self.server.execute(|hazel| {
            let requests = hazel.compositor.take_window_capture_requests();
            requests.iter().map(|(_, request)| (request.region.size.w, request.region.size.h)).collect()
        })
    }

    fn run_lua(&mut self, chunk: &'static str) {
        self.server.execute(|hazel| hazel.lua.lua.load(chunk).exec()).unwrap();
        self.server.turn();
        self.recorder.roundtrip(&mut self.server).unwrap();
    }

    fn is_told_to_draw_the_next_frame(&mut self) -> bool {
        let drawn = Arc::new(AtomicBool::new(false));
        self.surface.frame(&self.application.handle(), drawn.clone());
        self.surface.commit();
        self.application.roundtrip(&mut self.server).unwrap();
        let output = self.output.clone();
        self.server.execute(|hazel| hazel.compositor.send_frame_callbacks(&output));
        self.application.roundtrip(&mut self.server).unwrap();
        drawn.load(Ordering::SeqCst)
    }

    fn is_shown_on_the_output(&mut self) -> bool {
        let output = self.output.clone();
        self.server.execute(|hazel| {
            let mut shown = false;
            hazel.compositor.for_each_surface_shown_on(&output, |_, _| shown = true);
            shown
        })
    }

    fn close(&mut self) {
        self.toplevel.destroy();
        self.shell_surface.destroy();
        self.surface.destroy();
        self.application.roundtrip(&mut self.server).unwrap();
        self.server.turn();
        self.recorder.roundtrip(&mut self.server).unwrap();
    }
}

#[test]
fn a_window_session_is_told_the_size_of_the_window() {
    let window = SharedWindow::captured();

    assert!(window.recorder.has_received("ext_image_copy_capture_session_v1.BufferSize { width: 200, height: 150 }"));
}

#[test]
fn a_window_on_a_scaled_output_is_captured_at_the_pixel_size_it_draws() {
    let mut window = SharedWindow::open();
    window.output.change_current_state(None, None, Some(Scale::Fractional(1.5)), None);
    window.start_session();

    assert!(window.recorder.has_received("ext_image_copy_capture_session_v1.BufferSize { width: 300, height: 225 }"));
}

#[test]
fn a_window_copy_waits_for_its_window_and_not_for_the_output() {
    let mut window = SharedWindow::captured();
    window.ask_for_a_copy((200, 150));

    let output = window.output.clone();
    window.server.execute(|hazel| assert!(hazel.compositor.take_capture_requests(&output).is_empty()));
    assert_eq!(window.waiting_copy_sizes(), [(200, 150)]);
}

#[test]
fn a_hidden_window_keeps_drawing_while_it_is_captured() {
    let mut window = SharedWindow::open();
    window.run_lua("wm.windows[1].box.visible = false");
    assert!(!window.is_told_to_draw_the_next_frame());

    window.start_session();
    assert!(window.is_told_to_draw_the_next_frame());
    assert!(window.is_shown_on_the_output());
    window.ask_for_a_copy((200, 150));
    assert_eq!(window.waiting_copy_sizes(), [(200, 150)]);

    window.session.take().expect("a session").destroy();
    window.recorder.roundtrip(&mut window.server).unwrap();
    assert!(!window.is_told_to_draw_the_next_frame());
    assert!(!window.is_shown_on_the_output());
}

#[test]
fn a_window_outside_every_output_is_shown_only_while_captured() {
    let mut window = SharedWindow::open();
    window.run_lua("wm.windows[1].box.position = Point(5000, 0)");
    assert!(!window.is_shown_on_the_output());

    window.start_session();
    assert!(window.is_shown_on_the_output());
}

#[test]
fn a_resized_window_gets_new_constraints_and_the_copy_of_the_old_size_fails() {
    let mut window = SharedWindow::captured();
    window.ask_for_a_copy((200, 150));

    window.application.attach_and_commit(&mut window.server, &window.surface, (300, 200));
    window.server.turn();
    window.recorder.roundtrip(&mut window.server).unwrap();

    assert!(window.recorder.has_received("ext_image_copy_capture_session_v1.BufferSize { width: 300, height: 200 }"));
    assert!(window.recorder.has_received("ext_image_copy_capture_frame_v1.Failed { reason: Value(BufferConstraints) }"));
    window.ask_for_a_copy((300, 200));
    assert_eq!(window.waiting_copy_sizes(), [(300, 200)]);
}

#[test]
fn closing_the_window_stops_the_session_and_its_copy() {
    let mut window = SharedWindow::captured();
    window.ask_for_a_copy((200, 150));

    window.close();

    assert!(window.recorder.has_received("ext_image_copy_capture_session_v1.Stopped"));
    assert!(window.recorder.has_received("ext_image_copy_capture_frame_v1.Failed { reason: Value(Stopped) }"));
    assert_eq!(window.waiting_copy_sizes(), [] as [(i32, i32); 0]);
}

#[test]
fn a_copy_asked_of_a_stopped_window_session_fails_as_stopped() {
    let mut window = SharedWindow::captured();
    window.close();

    window.ask_for_a_copy((200, 150));

    assert!(window.recorder.has_received("ext_image_copy_capture_frame_v1.Failed { reason: Value(Stopped) }"));
}
