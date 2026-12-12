use std::{
    cell::RefCell,
    io,
    sync::Once,
    thread::sleep,
    time::{Duration, Instant},
};

use tracing::Level;

use super::*;
use crate::compositor::headless_session::HeadlessHazel;

const SLOW: Duration = Duration::from_millis(150);
const SLOW_ONLY_TOGETHER: Duration = Duration::from_millis(60);
const SPIN: &str = "local function spin() local started = Timer.now() while Timer.now() - started < 150 do end end";

thread_local! {
    static LOGGED: RefCell<Vec<u8>> = RefCell::default();
}

struct ThisThreadsLog;

impl io::Write for ThisThreadsLog {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        LOGGED.with_borrow_mut(|logged| logged.extend_from_slice(bytes));
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn stall_lines_of(run: impl FnOnce()) -> Vec<String> {
    static SUBSCRIBED: Once = Once::new();
    SUBSCRIBED.call_once(|| tracing_subscriber::fmt().with_ansi(false).with_max_level(Level::WARN).with_writer(|| ThisThreadsLog).init());
    LOGGED.take();
    run();
    let logged = String::from_utf8(LOGGED.take()).expect("utf-8");
    logged.lines().filter_map(|line| line.find("stall:").map(|start| line[start..].to_owned())).collect()
}

fn hazel_running(code: &str) -> HeadlessHazel {
    let mut server = HeadlessHazel::start();
    server.execute(|hazel| hazel.lua.lua.load(code).exec()).expect("lua");
    server
}

fn assert_one_line(lines: &[String], start: &str) {
    assert!(lines.len() == 1 && lines[0].starts_with(start), "{lines:?}");
}

fn run_turn_of(run: impl FnOnce()) {
    RECORD.with_borrow_mut(|record| {
        record.waiting_since = Some(Instant::now());
        record.wake_up();
    });
    run();
    end_turn();
}

#[test]
fn a_slow_lua_handler_is_warned_about_by_owner_and_event() {
    let mut server = hazel_running(&format!("{SPIN} local spun wm:on('tick', function() if not spun then spun = true spin() end end)"));
    let lines = stall_lines_of(|| server.turn());
    assert_one_line(&lines, "stall: Lua wm tick event took 1");
    server.execute(|hazel| hazel.lua.lua.load(format!("{SPIN} wm.outputs:on('added', spin)")).exec()).expect("lua");
    let lines = stall_lines_of(|| drop(server.add_output("slow", 800, 600)));
    assert_one_line(&lines, "stall: Lua wm.outputs added event took 1");
}

#[test]
fn a_fast_turn_logs_nothing() {
    let mut server = hazel_running("ticks = 0 wm:on('tick', function() ticks = ticks + 1 end) Timer.every(1, function() end)");
    let lines = stall_lines_of(|| {
        for _ in 0..5 {
            server.turn();
        }
    });
    assert_eq!(lines, [] as [String; 0]);
    assert_eq!(server.hazel.lua.lua.globals().get::<u32>("ticks").expect("ticks"), 5);
}

#[test]
fn a_slow_config_load_is_one_warning_naming_what_was_slow_inside() {
    let dir = std::env::temp_dir().join(format!("hazel-slow-config-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("main.lua"), format!("wm.instruction_budget = 1000000000 {SPIN} wm:on('ready', spin)")).expect("main.lua");
    let mut server = HeadlessHazel::start();
    for name in ["config load", "config reload"] {
        let lines = stall_lines_of(|| server.execute(|hazel| hazel.load_lua_from(Ok(dir.clone()))));
        assert_one_line(&lines, &format!("stall: {name} took 1"));
        assert!(lines[0].contains(" ms, slowest inside: Lua wm ready event 1"), "{lines:?}");
    }
    std::fs::remove_dir_all(dir).expect("cleanup");
}

#[test]
fn work_explained_by_slow_work_inside_it_is_not_warned_about_again() {
    let event = Work::LuaEvent { owner: "window", event: "closed" };
    let lines = stall_lines_of(|| run_turn_of(|| warn_if_slow(Work::ClientRequests, || warn_if_slow(event, || sleep(SLOW)))));
    assert_one_line(&lines, "stall: Lua window closed event took 1");
}

#[test]
fn a_turn_slow_only_as_a_whole_lists_its_slowest_work() {
    let lines = stall_lines_of(|| {
        let mut record = StallRecord::default();
        for (work, took) in [(Work::ClientRequests, SLOW_ONLY_TOGETHER), (Work::EndOfTurn, SLOW_ONLY_TOGETHER + SHORTEST_LISTED_WORK * 5)] {
            let start = record.begin_work(work);
            record.finish_work(&start, work, took);
        }
        record.finish_work(&WorkStart::default(), Work::EventLoopTurn, SLOW_ONLY_TOGETHER * 2 + SHORTEST_LISTED_WORK * 5);
    });
    assert_eq!(lines, ["stall: event loop turn took 125 ms, slowest inside: end of turn work 65 ms, client requests 60 ms"]);
}

#[test]
fn a_lua_timer_run_long_after_it_was_due_is_warned_about() {
    let mut server = hazel_running("Timer.after(0, function() end)");
    sleep(SLOW);
    let lines = stall_lines_of(|| server.turn());
    assert_one_line(&lines, "stall: Lua timer handled 1");
}

#[test]
fn time_lost_between_two_turns_is_a_late_wakeup() {
    let mut server = HeadlessHazel::start();
    server.turn();
    sleep(SLOW);
    let lines = stall_lines_of(|| server.turn());
    assert_one_line(&lines, "stall: event loop wakeup handled 1");
}

#[test]
fn an_event_loop_that_oversleeps_is_warned_about() {
    let mut server = HeadlessHazel::start();
    let lines = stall_lines_of(|| server.dispatch_events_for(SLOW));
    assert_one_line(&lines, "stall: event loop wakeup handled 1");
}
