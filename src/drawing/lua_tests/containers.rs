use std::{thread, time::Duration};

use crate::{
    compositor::Hazel,
    lua::tests::session::{HANDLES, Session},
};

fn session(name: &str) -> Session {
    let mut session = Session::start(name);
    session.run(HANDLES);
    session
}

fn error_of(session: &mut Session, code: &str) -> String {
    session.evaluate(code).expect_err("the code should fail").to_string()
}

#[test]
fn a_container_has_its_fields_and_defaults() {
    let mut session = session("container-fields");
    session.run(
        r#"
        local c = DrawableContainer()
        assert(c.kind == "container" and tostring(c) == "DrawableContainer")
        assert(c.flow == nil and c.clip == false and c.child_spring == nil)
        assert(c.gap:now() == 0)
        local padding = c.padding:now()
        assert(padding.top == 0 and padding.left == 0)
        assert(#c.drawables == 0)
        c.flow = "column" c.gap = 4 c.padding = Insets(1, 2) c.clip = true c.child_spring = { stiffness = 300 }
        assert(c.flow == "column" and c.gap:now() == 4 and c.padding:now().left == 2 and c.clip and c.child_spring.stiffness == 300)
        c.flow = nil c.child_spring = nil
        assert(c.flow == nil and c.child_spring == nil)
        "#,
    );
}

#[test]
fn a_container_takes_its_children_in_the_spec_and_through_its_list() {
    let mut session = session("container-children");
    session.run(
        r#"
        a, b = DrawableRect(), DrawableRect()
        c = DrawableContainer { flow = "row", gap = 2, drawables = { a } }
        assert(#c.drawables == 1 and c.drawables[1] == a)
        c.drawables:add(b)
        assert(#c.drawables == 2)
        assert(c.drawables:remove(a) and #c.drawables == 1)
        c.drawables = { a, b }
        assert(#c.drawables == 2 and c.drawables[1] == a)
        c.drawables:clear()
        assert(#c.drawables == 0)
        "#,
    );
}

#[test]
fn a_container_in_a_list_is_refused_a_second_list_and_itself() {
    let mut session = session("container-one-list");
    session.run("inner = DrawableContainer() outer = DrawableContainer() wm.drawables:add(inner)");
    let error = error_of(&mut session, "outer.drawables:add(inner)");
    assert!(error.contains("one list at a time"), "{error}");
    session.run("wm.drawables:remove(inner) outer.drawables:add(inner)");
    let error = error_of(&mut session, "inner.drawables:add(outer)");
    assert!(error.contains("cannot hold itself"), "{error}");
    let error = error_of(&mut session, "outer.drawables:add(outer)");
    assert!(error.contains("cannot hold itself"), "{error}");
}

#[test]
fn flow_and_the_other_fields_refuse_what_they_cannot_take() {
    let mut session = session("container-bad-fields");
    let error = error_of(&mut session, "DrawableContainer { flow = 'diagonal' }");
    assert!(error.contains("flow must be \"row\" or \"column\""), "{error}");
    let error = error_of(&mut session, "DrawableContainer().gap = -1");
    assert!(error.contains("gap must be between 0"), "{error}");
    let error = error_of(&mut session, "DrawableRect { drawables = {} }");
    assert!(error.contains("DrawableRect has no field \"drawables\""), "{error}");
    let error = error_of(&mut session, "DrawableContainer().drawn_rect = Rect(0, 0, 1, 1)");
    assert!(error.contains("read-only"), "{error}");
}

#[test]
fn align_takes_a_point_or_an_animated_point_and_replaces_align_x_and_align_y() {
    let mut session = session("align-field");
    session.run(
        r#"
        local text = DrawableText { text = "x", align = Point(0.5, 1) }
        assert(text.align:now().x == 0.5 and text.align:now().y == 1)
        text.align = Animated.tween(Point(1, 1), 100)
        assert(DrawableText().align:now().x == 0 and DrawableText().align:now().y == 0)
        local window_default = DrawableImage
        assert(DrawableContainer ~= nil)
        "#,
    );
    let error = error_of(&mut session, "DrawableText().align_x");
    assert!(error.contains("DrawableText has no field \"align_x\""), "{error}");
    let error = error_of(&mut session, "DrawableText { align_x = 'left' }");
    assert!(error.contains("no field \"align_x\""), "{error}");
    let error = error_of(&mut session, "DrawableRect().align");
    assert!(error.contains("DrawableRect has no field \"align\""), "{error}");
}

#[test]
fn nested_containers_lay_out_and_report_where_they_were_drawn() {
    let mut session = session("container-drawn-rect");
    session.run(
        r#"
        leaf = DrawableRect { size = Size(30, 10) }
        second = DrawableRect { size = Size(30, 10) }
        column = DrawableContainer { flow = "column", gap = 5, padding = Insets(2), position = Point(100, 50), drawables = { leaf, second } }
        output().drawables:add(column)
        "#,
    );
    session.server.turn();
    session.run(
        "
        local c, l, s = column.drawn_rect, leaf.drawn_rect, second.drawn_rect
        assert(c.x == 100 and c.y == 50 and c.width == 34 and c.height == 29, tostring(c))
        assert(l.x == 102 and l.y == 52 and l.width == 30 and l.height == 10, tostring(l))
        assert(s.x == 102 and s.y == 67, tostring(s))
        ",
    );
    session.run("leaf.visible = false");
    session.server.turn();
    session.run("local s = second.drawn_rect assert(s.y == 52, tostring(s)) assert(leaf.drawn_rect == nil)");
}

#[test]
fn a_child_removed_from_a_container_with_a_spring_leaves_after_it_shrinks() {
    let mut session = session("container-spring");
    session.run(
        r#"
        first, second = DrawableRect { size = Size(20, 20) }, DrawableRect { size = Size(20, 20) }
        column = DrawableContainer { flow = "column", child_spring = {}, left = 0, top = 0, drawables = { first, second } }
        output().drawables:add(column)
        "#,
    );
    session.server.turn();
    session.run("assert(second.drawn_rect.y == 20)");
    session.run("column.drawables:remove(first)");
    assert!(session.evaluate("return #column.drawables == 1").unwrap());
    session.server.turn();
    session.run("assert(first.drawn_rect ~= nil, 'still drawn while it shrinks')");
    for _ in 0..200 {
        thread::sleep(Duration::from_millis(10));
        session.server.execute(Hazel::prepare_frame);
        session.server.turn();
        if session.evaluate("return first.drawn_rect == nil").unwrap() {
            break;
        }
    }
    session.run("assert(first.drawn_rect == nil and second.drawn_rect.y == 0, tostring(second.drawn_rect))");
}
