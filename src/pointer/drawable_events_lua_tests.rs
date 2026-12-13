use crate::lua::tests::session::{HANDLES, Session};

fn session(name: &str) -> Session {
    let mut session = Session::start(name);
    session.run(HANDLES);
    session.run(
        r##"
        log = {}
        function watch(drawable, name, events)
            for _, event in ipairs(events or { "pointer_enter", "pointer_leave", "pointer_move", "pointer_button", "pointer_scroll" }) do
                drawable:on(event, function(e, d)
                    assert(d == drawable)
                    log[#log + 1] = name .. ":" .. event
                end)
            end
        end
        function box(rect, z) return DrawableRect { rect = rect, color = "#ffffff", z = z } end
        "##,
    );
    session
}

fn point(session: &mut Session, x: i32, y: i32) {
    session.run(&format!("seat().pointer.position = Point({x}, {y})"));
}

fn assert_log(session: &mut Session, expected: &[&str]) {
    let expected = expected.iter().map(|entry| format!("{entry:?}")).collect::<Vec<_>>().join(", ");
    session.run(&format!(
        "local expected = {{ {expected} }} assert(#log == #expected, table.concat(log, ' ')) for i, entry in ipairs(expected) do assert(log[i] == entry, table.concat(log, ' ')) end log = {{}}"
    ));
}

#[test]
fn a_drawable_hears_the_pointer_enter_move_and_leave() {
    let mut session = session("drawable-enter-leave");
    session.run(r#"a = box(Rect(100, 100, 200, 100)) watch(a, "a", { "pointer_enter", "pointer_leave", "pointer_move" }) output().drawables:add(a)"#);
    session.server.turn();
    point(&mut session, 50, 50);
    assert_log(&mut session, &[]);
    point(&mut session, 150, 150);
    assert_log(&mut session, &["a:pointer_enter", "a:pointer_move"]);
    point(&mut session, 160, 150);
    assert_log(&mut session, &["a:pointer_move"]);
    point(&mut session, 500, 500);
    assert_log(&mut session, &["a:pointer_leave"]);
}

#[test]
fn a_drawable_that_moves_under_a_still_pointer_gets_enter_and_leave() {
    let mut session = session("drawable-moves-under");
    point(&mut session, 150, 150);
    session.run(r#"a = box(Rect(400, 100, 100, 100)) watch(a, "a", { "pointer_enter", "pointer_leave" }) output().drawables:add(a)"#);
    session.server.turn();
    assert_log(&mut session, &[]);
    session.run("a.left = 120");
    session.server.turn();
    assert_log(&mut session, &["a:pointer_enter"]);
    session.run("a.left = 400");
    session.server.turn();
    assert_log(&mut session, &["a:pointer_leave"]);
    session.run("a.visible = false a.left = 120 a.visible = true");
    session.server.turn();
    assert_log(&mut session, &["a:pointer_enter"]);
    session.run("output().drawables:remove(a)");
    session.server.turn();
    assert_log(&mut session, &["a:pointer_leave"]);
}

#[test]
fn the_front_most_drawable_hears_first_and_prevent_default_stops_the_ones_behind() {
    let mut session = session("drawable-order");
    session.run(
        r#"
        back = box(Rect(0, 0, 400, 400), 0)
        front = box(Rect(0, 0, 400, 400), 1)
        later = box(Rect(0, 0, 400, 400), 0)
        watch(back, "back", { "pointer_button" }) watch(front, "front", { "pointer_button" }) watch(later, "later", { "pointer_button" })
        output().drawables = { back, front, later }
        global = 0
        wm.input:on("pointer_button", function() global = global + 1 end)
        "#,
    );
    session.server.turn();
    point(&mut session, 50, 50);
    session.run("seat().pointer:click(Button.Left)");
    assert_log(
        &mut session,
        &["front:pointer_button", "later:pointer_button", "back:pointer_button", "front:pointer_button", "later:pointer_button", "back:pointer_button"],
    );
    session.run("assert(global == 2)");
    session.run("front:on('pointer_button', function(event) event:prevent_default() end)");
    session.run("seat().pointer:click(Button.Left)");
    assert_log(&mut session, &["front:pointer_button", "front:pointer_button"]);
    session.run("assert(global == 4, 'global handlers keep working')");
}

#[test]
fn a_drawable_behind_a_window_is_not_reached_and_one_in_front_is() {
    let mut session = session("drawable-window-order");
    let _client = session.client_with_window();
    session.run("window().box.position = Point(100, 100)");
    point(&mut session, 650, 650);
    session.run(
        r##"
        behind = DrawableRect { rect = Rect(0, 0, 600, 600), color = "#ffffff", z = -1 }
        ahead = DrawableRect { rect = Rect(0, 0, 600, 600), color = "#ffffff", z = 1 }
        watch(behind, "behind", { "pointer_enter" }) watch(ahead, "ahead", { "pointer_enter" })
        wm.drawables:add(behind) wm.drawables:add(ahead)
        "##,
    );
    session.server.turn();
    point(&mut session, 150, 150);
    session.run("assert(seat().pointer:window_under() == window(), 'no window under the pointer')");
    assert_log(&mut session, &["ahead:pointer_enter"]);
    point(&mut session, 500, 500);
    assert_log(&mut session, &["behind:pointer_enter"]);
}

#[test]
fn a_press_keeps_moves_and_the_release_coming_to_the_drawable_until_release() {
    let mut session = session("drawable-capture");
    session.run(r#"a = box(Rect(100, 100, 100, 100)) watch(a, "a", { "pointer_move", "pointer_button" }) output().drawables:add(a)"#);
    session.server.turn();
    point(&mut session, 150, 150);
    assert_log(&mut session, &["a:pointer_move"]);
    session.run("seat().pointer:press(Button.Left)");
    assert_log(&mut session, &["a:pointer_button"]);
    point(&mut session, 600, 600);
    assert_log(&mut session, &["a:pointer_move"]);
    session.run("seat().pointer:release(Button.Left)");
    assert_log(&mut session, &["a:pointer_button"]);
    point(&mut session, 650, 650);
    assert_log(&mut session, &[]);
}

#[test]
fn a_container_hears_while_the_pointer_is_in_its_box_and_clip_hides_what_sticks_out() {
    let mut session = session("drawable-container");
    session.run(
        r#"
        child = box(Rect(0, 0, 100, 100))
        group = DrawableContainer { rect = Rect(200, 200, 50, 50), clip = true, drawables = { child } }
        watch(group, "group", { "pointer_enter", "pointer_leave" })
        watch(child, "child", { "pointer_enter", "pointer_leave" })
        output().drawables:add(group)
        "#,
    );
    session.server.turn();
    point(&mut session, 220, 220);
    assert_log(&mut session, &["child:pointer_enter", "group:pointer_enter"]);
    point(&mut session, 280, 280);
    assert_log(&mut session, &["child:pointer_leave", "group:pointer_leave"]);
    session.run("group.clip = false");
    session.server.turn();
    assert_log(&mut session, &["child:pointer_enter"]);
}

#[test]
fn scrolling_reaches_the_drawable_under_the_pointer() {
    let mut session = session("drawable-scroll");
    session.run(r#"a = box(Rect(100, 100, 100, 100)) watch(a, "a", { "pointer_scroll" }) output().drawables:add(a)"#);
    session.server.turn();
    point(&mut session, 150, 150);
    session.run("seat().pointer:scroll(0, 1)");
    assert_log(&mut session, &["a:pointer_scroll"]);
    point(&mut session, 500, 500);
    session.run("seat().pointer:scroll(0, 1)");
    assert_log(&mut session, &[]);
}

#[test]
fn drawn_rect_is_where_the_drawable_was_last_drawn() {
    let mut session = session("drawable-drawn-rect");
    session.run("a = box(Rect(100, 120, 30, 40)) assert(a.drawn_rect == nil) output().drawables:add(a)");
    session.server.turn();
    session.run("local r = a.drawn_rect assert(r and r.x == 100 and r.y == 120 and r.width == 30 and r.height == 40, tostring(r))");
    session.run("assert(a:contains(Point(110, 130)) and not a:contains(Point(10, 10)))");
}
