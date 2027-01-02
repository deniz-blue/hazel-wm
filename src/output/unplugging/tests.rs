use std::time::{Duration, Instant};

use smithay::output::{Mode, Output, PhysicalProperties, Subpixel};

use super::{disconnect_delay, is_output_unplugged, remember_screen_edid};
use crate::{compositor::headless_session::HeadlessHazel, output::is_output_drawn, surface::shown_on_output::ShownOnOutput};

const THIS_SCREEN: &[u8] = b"this screen";
const ANOTHER_SCREEN: &[u8] = b"another screen";
const SHORT_DELAY: Duration = Duration::from_millis(50);
const LONGER_THAN_THE_SHORT_DELAY: Duration = Duration::from_millis(200);

fn screen(connector: &str, edid: Option<&[u8]>) -> Output {
    let output = Output::new(
        connector.to_owned(),
        PhysicalProperties { size: (0, 0).into(), subpixel: Subpixel::Unknown, make: String::new(), model: String::new(), serial_number: String::new() },
    );
    output.change_current_state(Some(Mode { size: (800, 600).into(), refresh: 60_000 }), None, None, None);
    remember_screen_edid(&output, edid.map(<[u8]>::to_vec));
    output
}

fn run(server: &mut HeadlessHazel, script: &str) {
    let lua = server.hazel.lua.lua.clone();
    server.execute(|_| lua.load(script).exec()).unwrap_or_else(|error| panic!("{error}"));
}

fn with_a_screen(edid: Option<&[u8]>) -> (HeadlessHazel, Output) {
    let mut server = HeadlessHazel::start();
    let output = screen("DP-2", edid);
    server.execute(|hazel| hazel.plug_in_output(&output, Instant::now()));
    run(
        &mut server,
        "heard = '' for _, name in ipairs({ 'added', 'removed', 'changed' }) do wm.outputs:on(name, function(output) heard = heard .. name .. ' ' .. output.name .. ';' end) end",
    );
    (server, output)
}

fn unplug(server: &mut HeadlessHazel, output: &Output) {
    server.execute(|hazel| hazel.unplug_output(output, Instant::now()));
}

fn plug_in(server: &mut HeadlessHazel, output: &Output) {
    server.execute(|hazel| hazel.plug_in_output(output, Instant::now()));
}

fn heard(server: &HeadlessHazel) -> String {
    server.hazel.lua.lua.globals().get("heard").unwrap()
}

fn output_names(server: &HeadlessHazel) -> Vec<String> {
    server.hazel.compositor.all_outputs.iter().map(Output::name).collect()
}

fn waiting_output(server: &HeadlessHazel, connector: &str, edid: Option<&[u8]>) -> Option<Output> {
    server.hazel.compositor.unplugged_output_showing(connector, edid)
}

#[test]
fn a_screen_back_within_the_delay_is_the_same_output_and_lua_hears_nothing() {
    let (mut server, output) = with_a_screen(Some(THIS_SCREEN));
    server.execute(|hazel| hazel.set_disconnect_delay(&output, SHORT_DELAY));

    unplug(&mut server, &output);
    assert!(is_output_unplugged(&output) && !is_output_drawn(&output));
    assert_eq!(output_names(&server), ["DP-2"]);
    assert_eq!(waiting_output(&server, "DP-2", Some(THIS_SCREEN)), Some(output.clone()));

    plug_in(&mut server, &output);
    server.dispatch_events_for(LONGER_THAN_THE_SHORT_DELAY);

    assert!(is_output_drawn(&output));
    assert_eq!(output_names(&server), ["DP-2"]);
    assert_eq!(heard(&server), "");
}

#[test]
fn a_screen_gone_for_longer_than_the_delay_is_removed() {
    let (mut server, output) = with_a_screen(Some(THIS_SCREEN));
    server.execute(|hazel| hazel.set_disconnect_delay(&output, SHORT_DELAY));

    unplug(&mut server, &output);
    assert_eq!(heard(&server), "");
    server.dispatch_events_for(LONGER_THAN_THE_SHORT_DELAY);

    assert_eq!(heard(&server), "removed DP-2;");
    assert_eq!(output_names(&server), [] as [String; 0]);
}

#[test]
fn another_screen_on_the_connector_removes_the_waiting_output_before_it_is_added() {
    let (mut server, output) = with_a_screen(Some(THIS_SCREEN));
    unplug(&mut server, &output);

    assert_eq!(waiting_output(&server, "DP-2", Some(ANOTHER_SCREEN)), None);
    plug_in(&mut server, &screen("DP-2", Some(ANOTHER_SCREEN)));

    assert_eq!(heard(&server), "removed DP-2;added DP-2;");
    assert_eq!(output_names(&server), ["DP-2"]);
}

#[test]
fn a_screen_is_only_the_same_one_with_an_edid_on_the_same_connector() {
    let (mut server, output) = with_a_screen(Some(THIS_SCREEN));
    unplug(&mut server, &output);
    assert_eq!(waiting_output(&server, "DP-3", Some(THIS_SCREEN)), None);
    assert_eq!(waiting_output(&server, "DP-2", None), None);

    let (mut server, output) = with_a_screen(None);
    unplug(&mut server, &output);
    assert_eq!(waiting_output(&server, "DP-2", None), None);
}

#[test]
fn with_no_delay_the_output_goes_with_its_screen() {
    let (mut server, output) = with_a_screen(Some(THIS_SCREEN));
    run(&mut server, "wm.outputs:name('DP-2').disconnect_delay = 0");

    unplug(&mut server, &output);

    assert_eq!(heard(&server), "removed DP-2;");
    assert_eq!(output_names(&server), [] as [String; 0]);
}

#[test]
fn shortening_the_delay_while_an_output_waits_counts() {
    let (mut server, output) = with_a_screen(Some(THIS_SCREEN));
    run(&mut server, "wm.outputs:name('DP-2').disconnect_delay = 60000");
    unplug(&mut server, &output);
    server.dispatch_events_for(LONGER_THAN_THE_SHORT_DELAY);
    assert_eq!(heard(&server), "");

    run(&mut server, "wm.outputs:name('DP-2').disconnect_delay = 50");
    server.dispatch_events_for(LONGER_THAN_THE_SHORT_DELAY);

    assert_eq!(heard(&server), "removed DP-2;");
}

fn overdue_while_probes_are_awaited(results: u32) -> (HeadlessHazel, Output) {
    let (mut server, output) = with_a_screen(Some(THIS_SCREEN));
    server.execute(|hazel| hazel.set_disconnect_delay(&output, SHORT_DELAY));
    unplug(&mut server, &output);
    server.pretend_probe_results_are_awaited(results);
    server.dispatch_events_for(LONGER_THAN_THE_SHORT_DELAY);
    assert_eq!(heard(&server), "");
    (server, output)
}

#[test]
fn a_screen_the_awaited_probe_finds_again_is_kept_however_late_the_answer_is() {
    let (mut server, output) = overdue_while_probes_are_awaited(1);

    plug_in(&mut server, &output);
    server.finish_pretended_probe();

    assert_eq!(heard(&server), "");
    assert!(is_output_drawn(&output));
}

#[test]
fn an_overdue_output_the_awaited_probe_does_not_find_is_removed() {
    let (mut server, _) = overdue_while_probes_are_awaited(1);

    server.finish_pretended_probe();

    assert_eq!(heard(&server), "removed DP-2;");
}

#[test]
fn a_change_seen_during_a_probe_leaves_the_answer_to_the_one_after_it() {
    let (mut server, _) = overdue_while_probes_are_awaited(2);

    server.finish_pretended_probe();
    assert_eq!(heard(&server), "");
    server.finish_pretended_probe();

    assert_eq!(heard(&server), "removed DP-2;");
}

#[test]
fn an_overdue_output_no_probe_will_answer_for_is_removed() {
    let (mut server, _) = overdue_while_probes_are_awaited(1);

    server.pretend_probe_results_are_awaited(0);
    server.execute(|hazel| hazel.recheck_overdue_outputs(0, |_| true));

    assert_eq!(heard(&server), "removed DP-2;");
}

#[test]
fn assigning_the_delay_while_the_output_is_being_removed_removes_it_once() {
    let (mut server, output) = with_a_screen(Some(THIS_SCREEN));
    server.execute(|hazel| hazel.set_disconnect_delay(&output, SHORT_DELAY));
    run(&mut server, "wm.outputs:on('removed', function(output) output.disconnect_delay = 10 end)");

    unplug(&mut server, &output);
    server.dispatch_events_for(LONGER_THAN_THE_SHORT_DELAY);

    assert_eq!(heard(&server), "removed DP-2;");
}

#[test]
fn lengthening_the_delay_while_an_output_waits_counts() {
    let (mut server, output) = with_a_screen(Some(THIS_SCREEN));
    server.execute(|hazel| hazel.set_disconnect_delay(&output, SHORT_DELAY));
    unplug(&mut server, &output);

    run(&mut server, "wm.outputs:name('DP-2').disconnect_delay = 60000");
    server.dispatch_events_for(LONGER_THAN_THE_SHORT_DELAY);

    assert_eq!(heard(&server), "");
    assert!(is_output_unplugged(&output));
}

#[test]
fn lua_reads_the_delay_in_milliseconds_and_cannot_make_it_negative() {
    let (mut server, output) = with_a_screen(Some(THIS_SCREEN));

    run(&mut server, "assert(wm.outputs:name('DP-2').disconnect_delay == 1000)");
    run(&mut server, "assert(not pcall(function() wm.outputs:name('DP-2').disconnect_delay = -1 end))");
    run(&mut server, "wm.outputs:name('DP-2').disconnect_delay = 250");

    assert_eq!(disconnect_delay(&output), Duration::from_millis(250));
}

#[test]
fn a_mode_that_changed_while_the_screen_was_gone_is_announced() {
    let (mut server, output) = with_a_screen(Some(THIS_SCREEN));
    unplug(&mut server, &output);

    output.change_current_state(Some(Mode { size: (640, 480).into(), refresh: 60_000 }), None, None, None);
    plug_in(&mut server, &output);

    assert_eq!(heard(&server), "changed DP-2;");
}

#[test]
fn a_window_on_a_gone_screen_is_off_screen_until_the_screen_returns() {
    let (mut server, output) = with_a_screen(Some(THIS_SCREEN));
    let mut application = server.connect();
    application.map_window(&mut server, (200, 150));
    let shows_a_window = |server: &HeadlessHazel| {
        let mut shown = false;
        server.hazel.compositor.for_each_shown_on(&output, |what| shown |= matches!(what, ShownOnOutput::Window(_)));
        shown
    };
    assert!(shows_a_window(&server));

    unplug(&mut server, &output);
    assert!(!shows_a_window(&server));

    plug_in(&mut server, &output);
    assert!(shows_a_window(&server));
}
