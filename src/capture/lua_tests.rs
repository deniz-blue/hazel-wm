use smithay::output::Output;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_protocols::ext::{
    image_capture_source::v1::client::ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1,
    image_copy_capture::v1::client::{
        ext_image_copy_capture_frame_v1::ExtImageCopyCaptureFrameV1,
        ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
        ext_image_copy_capture_session_v1::ExtImageCopyCaptureSessionV1,
    },
};
use wayland_protocols_wlr::screencopy::v1::client::{zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1, zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1};

use crate::compositor::headless_session::{HeadlessHazel, Recorded, TestConnection};

const SCREENCOPY_FAILED: &str = "zwlr_screencopy_frame_v1.Failed";
const IMAGE_COPY_FAILED: &str = "ext_image_copy_capture_frame_v1.Failed";

fn started() -> (HeadlessHazel, Output, TestConnection, WlOutput) {
    let mut server = HeadlessHazel::start();
    let output = server.add_output("test", 640, 480);
    let mut client = server.connect();
    let bound = client.bind();
    (server, output, client, bound)
}

fn copy_with_screencopy(client: &mut TestConnection, output: &WlOutput) {
    let manager: ZwlrScreencopyManagerV1 = client.bind();
    let frame: ZwlrScreencopyFrameV1 = manager.capture_output(0, output, &client.handle(), Recorded);
    frame.copy(&client.shm_buffer((640, 480), 640 * 4));
}

fn copy_with_image_copy_capture(client: &mut TestConnection, output: &WlOutput) {
    let sources: ExtOutputImageCaptureSourceManagerV1 = client.bind();
    let source = sources.create_source(output, &client.handle(), Recorded);
    let manager: ExtImageCopyCaptureManagerV1 = client.bind();
    let session: ExtImageCopyCaptureSessionV1 = manager.create_session(&source, Options::empty(), &client.handle(), Recorded);
    let frame: ExtImageCopyCaptureFrameV1 = session.create_frame(&client.handle(), Recorded);
    frame.attach_buffer(&client.shm_buffer((640, 480), 640 * 4));
    frame.capture();
}

fn run(server: &mut HeadlessHazel, script: &str) {
    let lua = server.hazel.lua.lua.clone();
    server.execute(|_| lua.load(script).exec()).unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn a_capture_of_a_drawn_output_waits_for_its_next_frame() {
    let (mut server, output, mut client, bound) = started();
    copy_with_screencopy(&mut client, &bound);
    copy_with_image_copy_capture(&mut client, &bound);
    client.roundtrip(&mut server).unwrap();

    assert!(!client.has_received(SCREENCOPY_FAILED) && !client.has_received(IMAGE_COPY_FAILED));
    assert_eq!(server.hazel.compositor.take_capture_requests(&output).len(), 2);
}

#[test]
fn a_waiting_capture_is_failed_when_its_output_is_powered_off() {
    let (mut server, _, mut client, bound) = started();
    copy_with_screencopy(&mut client, &bound);
    copy_with_image_copy_capture(&mut client, &bound);
    client.roundtrip(&mut server).unwrap();

    run(&mut server, r#"wm.outputs:name("test").powered = false"#);
    client.roundtrip(&mut server).unwrap();

    assert!(client.has_received(SCREENCOPY_FAILED) && client.has_received(IMAGE_COPY_FAILED));
}

#[test]
fn a_waiting_capture_is_failed_when_its_outputs_screen_goes() {
    let (mut server, output, mut client, bound) = started();
    copy_with_screencopy(&mut client, &bound);
    copy_with_image_copy_capture(&mut client, &bound);
    client.roundtrip(&mut server).unwrap();

    server.execute(|hazel| hazel.unplug_output(&output, std::time::Instant::now()));
    client.roundtrip(&mut server).unwrap();

    assert!(client.has_received(SCREENCOPY_FAILED) && client.has_received(IMAGE_COPY_FAILED));
}

#[test]
fn a_capture_asked_of_a_removed_output_is_failed() {
    let (mut server, _, mut client, bound) = started();
    client.roundtrip(&mut server).unwrap();
    run(&mut server, r#"wm.outputs:name("test"):remove()"#);

    copy_with_screencopy(&mut client, &bound);
    client.roundtrip(&mut server).unwrap();
    client.roundtrip(&mut server).unwrap();

    assert!(client.has_received(SCREENCOPY_FAILED));
}

#[test]
fn a_screenshot_nothing_will_draw_is_not_kept() {
    let (mut server, ..) = started();
    run(&mut server, r#"wm:screenshot("/nowhere/main.png")"#);
    server.turn();
    assert_eq!(server.hazel.compositor.screenshot_requests.len(), 1);

    run(&mut server, r#"wm.outputs:name("test").powered = false; wm:screenshot("/nowhere/named.png", wm.outputs:name("test"))"#);
    server.turn();

    assert!(server.hazel.compositor.screenshot_requests.is_empty());
}
