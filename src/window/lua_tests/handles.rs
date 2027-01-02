use std::sync::{Arc, Weak};

use smithay::wayland::compositor::with_states;

use crate::{
    compositor::Hazel,
    lua::tests::session::{HANDLES, Session},
    window::shell_window::ShellWindow,
};

const KEEP_EVERY_HANDLE: &str = r"
held = window()
held_id = held.id
kept = { box = held.box, states = held.states, drawables = held.drawables, picture = DrawableWindow({ window = held }) }
";

fn lifetime_of_the_window_surface(hazel: &mut Hazel) -> Weak<()> {
    let surface = hazel.compositor.windows().next().and_then(ShellWindow::root_surface).expect("a window with a surface");
    let stored_with_the_surface = Arc::new(());
    let lifetime = Arc::downgrade(&stored_with_the_surface);
    with_states(&surface, |states| states.data_map.insert_if_missing_threadsafe(|| stored_with_the_surface));
    lifetime
}

fn session_after_closing_a_window(name: &str, set_up: &[&str]) -> Session {
    let mut session = Session::start(name);
    session.run(HANDLES);
    let mut client = session.server.connect();
    let (surface, shell_surface, toplevel) = client.map_toplevel(&mut session.server, (200, 150));
    toplevel.set_title("document".to_owned());
    client.roundtrip(&mut session.server).expect("title");
    for script in set_up {
        session.run(script);
    }
    let surface_lifetime = session.server.execute(lifetime_of_the_window_surface);

    toplevel.destroy();
    shell_surface.destroy();
    surface.destroy();
    client.roundtrip(&mut session.server).expect("close");
    assert!(surface_lifetime.upgrade().is_none(), "something still holds the closed window's surface");
    session
}

#[test]
fn the_events_about_a_window_do_not_keep_it() {
    session_after_closing_a_window("handle-events", &[]);
}

#[test]
fn a_kept_handle_does_not_keep_its_window() {
    session_after_closing_a_window("handle-kept", &[KEEP_EVERY_HANDLE]);
}

#[test]
fn the_closed_handler_still_reads_the_window() {
    let mut session = session_after_closing_a_window(
        "handle-closed-handler",
        &[r#"window():on("closed", function(closing) wm.data.seen = { title = closing.title, width = closing.size and closing.size.width } end)"#],
    );
    session.run(r#"assert(wm.data.seen.title == "document")"#);
}

#[test]
fn a_handle_to_a_gone_window_reads_nil() {
    let mut session = session_after_closing_a_window("handle-reads", &[KEEP_EVERY_HANDLE]);
    session.run(
        r#"
        for _, field in ipairs({ "title", "app_id", "size", "min_size", "max_size", "decoration", "parent", "data" }) do
            assert(held[field] == nil, field)
        end
        for _, field in ipairs({ "position", "size", "area", "opacity", "corner_radius", "blur_radius", "blur", "visible", "z", "input" }) do
            assert(kept.box[field] == nil, "box." .. field)
        end
        assert(held.has_content == false and #held.focused_seats == 0 and kept.states.fullscreen == false and #kept.drawables == 0)
        assert(kept.picture.window == nil)
        assert(held.id == held_id and held == held and tostring(held) == "Window(gone)", tostring(held))
        "#,
    );
}

#[test]
fn a_handle_to_a_gone_window_changes_nothing() {
    let mut session = session_after_closing_a_window("handle-writes", &[KEEP_EVERY_HANDLE]);
    let _other = session.client_with_window();
    session.run(
        r#"
        seat():focus(window())
        held:close()
        held:request_size({ width = 10, height = 10 })
        held.decoration = "server"
        held.box.position = Point(1, 1)
        held.box.opacity = 0.5
        held.box.blur = true
        held.box.visible = false
        held.box:raise()
        kept.states:set("fullscreen", true)
        seat():focus(held)
        "#,
    );
    session.turn_until("seat():focused('window') == window()");
}

#[test]
fn a_gone_windows_handle_in_data_is_dropped_by_a_reload() {
    let mut session = session_after_closing_a_window("handle-reload", &[KEEP_EVERY_HANDLE]);
    session.run("wm.data.kept = held; wm.data.count = 1");
    session.reload();
    session.run("assert(wm.data.count == 1 and wm.data.kept == nil)");
}
