use crate::{
    compositor::headless_session::TestConnection,
    lua::tests::session::{HANDLES, Session},
};

const SECOND_SEAT: &str = r#"
    function second() return wm.input.seats:name("second") end
    heard = {}
    wm.windows:on("new_window", function(window)
        window:on("focus", function(seat, focused)
            heard[#heard + 1] = seat.name .. (focused and " gained " or " lost ") .. tostring((seat.data or {}).note)
        end)
    end)
"#;

fn session_with_a_window_focused_by_a_second_seat(name: &str) -> (Session, TestConnection) {
    let mut session = Session::start(name);
    session.run(HANDLES);
    session.run(SECOND_SEAT);
    session.run("device():set_seat('second')");
    let client = session.client_with_window();
    session.run("second().data.note = 'mine' second():focus(window())");
    session.server.turn();
    session.run("assert(table.concat(heard, ', ') == 'second gained mine', table.concat(heard, ', '))");
    (session, client)
}

#[test]
fn unplugging_a_second_seat_takes_focus_from_its_window() {
    let (mut session, _client) = session_with_a_window_focused_by_a_second_seat("seat-unplug");
    session.server.unplug_keyboard_and_pointer();
    session.server.turn();
    session.run("assert(second() == nil)");
    session.run("assert(heard[2] == 'second lost mine', tostring(heard[2]))");

    session.server.plug_in_keyboard_and_pointer();
    session.run("device():set_seat('second') second():focus(window())");
    session.server.turn();
    session.run("assert(heard[3] == 'second gained nil', tostring(heard[3]))");
}

#[test]
fn focus_handlers_of_a_removed_seat_run_after_the_setter_that_removed_it() {
    let (mut session, _client) = session_with_a_window_focused_by_a_second_seat("seat-move");
    session.run("device():set_seat('seat0') assert(#heard == 1, 'a handler ran inside the setter')");
    session.server.turn();
    session.run("assert(heard[2] == 'second lost mine', tostring(heard[2]))");
}

#[test]
fn a_seat_that_comes_back_starts_with_an_empty_clipboard() {
    let mut session = Session::start("seat-clipboard");
    session.run(HANDLES);
    session.run(SECOND_SEAT);
    session.run("device():set_seat('second')");
    session.run(
        "changes = {} \
         second().clipboard:on('changed', function(offer) changes[#changes + 1] = offer and 'filled' or 'empty' end) \
         second().clipboard:set({ ['text/plain'] = 'hello' })",
    );
    session.server.turn();
    session.server.unplug_keyboard_and_pointer();
    session.server.turn();
    session.server.plug_in_keyboard_and_pointer();
    session.run("device():set_seat('second')");
    session.server.turn();
    session.run("assert(second().clipboard.current == nil)");
    session.run("assert(table.concat(changes, ' ') == 'filled empty', table.concat(changes, ' '))");
}
