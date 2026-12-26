use std::{
    thread,
    time::{Duration, Instant},
};

use crate::lua::tests::session::Session;

#[test]
fn a_child_that_writes_without_pause_holds_up_neither_a_turn_nor_its_timeout() {
    let mut session = Session::start("process-flood");
    session.run(
        r#"
        lines = 0
        Process.spawn("timeout", { "1", "yes", string.rep("x", 4000) }, {
            timeout = 100,
            on_stdout = function() lines = lines + 1 end,
            on_exit = function(report) timed_out = report.timed_out end,
        })
        "#,
    );
    thread::sleep(Duration::from_millis(200));
    let started = Instant::now();
    session.server.turn();
    session.run("assert(lines > 0 and lines <= 17, lines)");
    session.turn_until("timed_out ~= nil");
    assert!(started.elapsed() < Duration::from_millis(600), "{:?}", started.elapsed());
    session.run("assert(timed_out)");
}

#[test]
fn a_line_longer_than_the_limit_arrives_in_pieces() {
    let mut session = Session::start("process-long-line");
    session.run(
        r#"
        pieces, total = 0, 0
        Process.spawn("head", { "-c", "3000000", "/dev/zero" }, {
            on_stdout = function(line)
                assert(#line <= 1048576, #line)
                pieces, total = pieces + 1, total + #line
            end,
            on_exit = function() done = true end,
        })
        "#,
    );
    session.turn_until("done");
    session.run("assert(pieces == 3 and total == 3000000, pieces .. ' pieces, ' .. total .. ' bytes')");
}
