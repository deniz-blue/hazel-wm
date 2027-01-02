use std::{fs::File, io::Write, os::fd::AsFd};

use rustix::{
    fs::{MemfdFlags, memfd_create},
    pipe::pipe,
};
use smithay::output::Output;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_protocols_wlr::gamma_control::v1::client::{zwlr_gamma_control_manager_v1::ZwlrGammaControlManagerV1, zwlr_gamma_control_v1::ZwlrGammaControlV1};

use super::ramp::GammaRamp;
use crate::compositor::{
    Hazel,
    headless_session::{HeadlessHazel, Recorded, TestConnection},
};

const SIZE: u32 = 256;
const GAMMA_SIZE: &str = "zwlr_gamma_control_v1.GammaSize { size: 256 }";
const FAILED: &str = "zwlr_gamma_control_v1.Failed";

struct Session {
    server: HeadlessHazel,
    output: Output,
    client: TestConnection,
}

impl Session {
    fn with_gamma() -> Self {
        let mut server = HeadlessHazel::start();
        server.give_outputs_gamma(SIZE);
        let output = server.add_output("test", 640, 480);
        let client = server.connect();
        Self { server, output, client }
    }

    fn control(&mut self) -> ZwlrGammaControlV1 {
        control_on_first_output(&mut self.client, &mut self.server)
    }
}

fn control_on_first_output(client: &mut TestConnection, server: &mut HeadlessHazel) -> ZwlrGammaControlV1 {
    let manager: ZwlrGammaControlManagerV1 = client.bind();
    let wl_output: WlOutput = client.bind();
    let control = manager.get_gamma_control(&wl_output, &client.handle(), Recorded);
    client.roundtrip(server).expect("control");
    control
}

fn ramp_bytes(ramp: &GammaRamp) -> Vec<u8> {
    [&ramp.red, &ramp.green, &ramp.blue].into_iter().flatten().flat_map(|entry| entry.to_ne_bytes()).collect()
}

fn dim_ramp() -> GammaRamp {
    let mut ramp = GammaRamp::linear(SIZE as usize);
    ramp.blue.iter_mut().for_each(|entry| *entry /= 2);
    ramp
}

fn send_ramp(control: &ZwlrGammaControlV1, bytes: &[u8]) {
    let mut file = File::from(memfd_create("hazel-test-gamma", MemfdFlags::CLOEXEC).expect("memfd"));
    file.write_all(bytes).expect("write");
    control.set_gamma(file.as_fd());
}

fn count(client: &TestConnection, fragment: &str) -> usize {
    client.client.received.iter().filter(|event| event.contains(fragment)).count()
}

#[test]
fn a_control_starts_with_the_size_of_the_outputs_gamma() {
    let mut session = Session::with_gamma();
    session.control();
    assert!(session.client.has_received(GAMMA_SIZE));
    assert!(!session.client.has_received(FAILED));
}

#[test]
fn a_ramp_of_the_right_size_is_applied() {
    let mut session = Session::with_gamma();
    let control = session.control();
    send_ramp(&control, &ramp_bytes(&dim_ramp()));
    session.client.roundtrip(&mut session.server).expect("set_gamma");
    assert_eq!(session.server.applied_gamma("test"), Some(dim_ramp()));
    assert!(!session.client.has_received(FAILED));
}

#[test]
fn a_ramp_of_the_wrong_size_is_a_protocol_error() {
    let mut session = Session::with_gamma();
    let control = session.control();
    send_ramp(&control, &ramp_bytes(&GammaRamp::linear(128)));
    assert!(session.client.roundtrip(&mut session.server).is_err());
    assert_eq!(session.server.applied_gamma("test"), None);
}

#[test]
fn a_ramp_that_is_not_a_file_is_a_protocol_error() {
    let mut session = Session::with_gamma();
    let control = session.control();
    let (reader, mut writer) = pipe().map(|(reader, writer)| (reader, File::from(writer))).expect("pipe");
    writer.write_all(&ramp_bytes(&dim_ramp())).expect("write");
    control.set_gamma(reader.as_fd());
    assert!(session.client.roundtrip(&mut session.server).is_err());
    assert_eq!(session.server.applied_gamma("test"), None);
}

#[test]
fn a_second_control_on_the_same_output_fails_and_the_first_keeps_working() {
    let mut session = Session::with_gamma();
    let first = session.control();
    let mut other = session.server.connect();
    control_on_first_output(&mut other, &mut session.server);
    assert!(other.has_received(FAILED));
    assert!(!other.has_received(GAMMA_SIZE));
    send_ramp(&first, &ramp_bytes(&dim_ramp()));
    session.client.roundtrip(&mut session.server).expect("set_gamma");
    assert_eq!(session.server.applied_gamma("test"), Some(dim_ramp()));
}

#[test]
fn a_second_control_from_the_same_client_fails_too() {
    let mut session = Session::with_gamma();
    session.control();
    session.control();
    assert_eq!(count(&session.client, GAMMA_SIZE), 1);
    assert_eq!(count(&session.client, FAILED), 1);
}

#[test]
fn destroying_the_control_restores_the_gamma_and_frees_the_output() {
    let mut session = Session::with_gamma();
    let control = session.control();
    send_ramp(&control, &ramp_bytes(&dim_ramp()));
    session.client.roundtrip(&mut session.server).expect("set_gamma");
    control.destroy();
    session.client.roundtrip(&mut session.server).expect("destroy");
    assert_eq!(session.server.applied_gamma("test"), None);
    session.control();
    assert_eq!(count(&session.client, GAMMA_SIZE), 2);
    assert!(!session.client.has_received(FAILED));
}

#[test]
fn a_client_that_disconnects_restores_the_gamma() {
    let mut session = Session::with_gamma();
    let control = session.control();
    send_ramp(&control, &ramp_bytes(&dim_ramp()));
    session.client.roundtrip(&mut session.server).expect("set_gamma");
    session.server.disconnect(session.client);
    assert_eq!(session.server.applied_gamma("test"), None);
}

#[test]
fn an_output_without_gamma_fails_the_control() {
    let mut server = HeadlessHazel::start();
    server.add_output("test", 640, 480);
    let mut client = server.connect();
    control_on_first_output(&mut client, &mut server);
    assert!(client.has_received(FAILED));
    assert!(!client.has_received("GammaSize"));
}

#[test]
fn a_removed_output_fails_the_control_and_restores_the_gamma() {
    let mut session = Session::with_gamma();
    let control = session.control();
    send_ramp(&control, &ramp_bytes(&dim_ramp()));
    session.client.roundtrip(&mut session.server).expect("set_gamma");
    let output = session.output.clone();
    session.server.execute(|hazel| hazel.remove_virtual_output(&output)).expect("removed");
    session.client.roundtrip(&mut session.server).expect("failed");
    assert!(session.client.has_received(FAILED));
    assert_eq!(session.server.applied_gamma("test"), None);
}

#[test]
fn an_ignored_output_fails_the_control_and_restores_the_gamma() {
    let mut session = Session::with_gamma();
    let control = session.control();
    send_ramp(&control, &ramp_bytes(&dim_ramp()));
    session.client.roundtrip(&mut session.server).expect("set_gamma");
    let output = session.output.clone();
    session.server.execute(|hazel| hazel.set_output_ignored(&output, true));
    session.client.roundtrip(&mut session.server).expect("failed");
    assert!(session.client.has_received(FAILED));
    assert_eq!(session.server.applied_gamma("test"), None);
}

#[test]
fn setting_the_gamma_again_puts_the_ramp_back_after_something_else_changed_it() {
    let mut session = Session::with_gamma();
    let control = session.control();
    send_ramp(&control, &ramp_bytes(&dim_ramp()));
    session.client.roundtrip(&mut session.server).expect("set_gamma");
    let output = session.output.clone();
    session.server.execute(|hazel| hazel.backend.restore_gamma(&output));
    assert_eq!(session.server.applied_gamma("test"), None);
    session.server.execute(Hazel::set_gamma_again);
    assert_eq!(session.server.applied_gamma("test"), Some(dim_ramp()));
}

#[test]
fn a_control_that_never_set_a_ramp_sets_nothing_again() {
    let mut session = Session::with_gamma();
    session.control();
    session.server.execute(Hazel::set_gamma_again);
    assert_eq!(session.server.applied_gamma("test"), None);
}

#[test]
fn a_ramp_sent_while_the_screen_is_gone_is_applied_when_it_returns() {
    let mut session = Session::with_gamma();
    let control = session.control();
    let output = session.output.clone();
    session.server.execute(|hazel| hazel.unplug_output(&output, std::time::Instant::now()));

    send_ramp(&control, &ramp_bytes(&dim_ramp()));
    session.client.roundtrip(&mut session.server).expect("set_gamma");
    assert_eq!(session.server.applied_gamma("test"), None);

    session.server.execute(|hazel| hazel.plug_in_output(&output, std::time::Instant::now()));
    assert_eq!(session.server.applied_gamma("test"), Some(dim_ramp()));
    assert!(!session.client.has_received(FAILED));
}
