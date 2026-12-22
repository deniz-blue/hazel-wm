use wayland_client::protocol::{wl_compositor::WlCompositor, wl_surface::WlSurface};
use wayland_protocols::wp::{
    cursor_shape::v1::client::{wp_cursor_shape_device_v1::Shape, wp_cursor_shape_manager_v1::WpCursorShapeManagerV1},
    pointer_constraints::zv1::client::{
        zwp_locked_pointer_v1::ZwpLockedPointerV1,
        zwp_pointer_constraints_v1::{Lifetime, ZwpPointerConstraintsV1},
    },
};

use crate::{
    compositor::headless_session::Recorded,
    pointer::lua_tests::{FOCUS, Game, UNFOCUS},
};

struct CursorGame {
    game: Game,
    cursor: WlSurface,
    enter_serial: u32,
}

impl CursorGame {
    fn showing_its_own_cursor(name: &str) -> Self {
        let mut game = Game::under_the_pointer(name, "");
        game.run(FOCUS);
        game.run(r#"shapes = {} seat().pointer.cursor:on("app_shape_changed", function(cursor) shapes[#shapes + 1] = cursor.app_shape end)"#);
        let enter_serial = game.client.latest_serial("wl_pointer.Enter");
        let compositor: WlCompositor = game.client.bind();
        let cursor = compositor.create_surface(&game.client.handle(), Recorded);
        cursor.attach(Some(&game.client.shm_buffer((16, 16), 64)), 0, 0);
        let mut playing = Self { game, cursor, enter_serial };
        playing.show();
        playing.cursor.commit();
        playing.game.settle();
        playing
    }

    fn hide(&mut self) {
        self.game.pointer.set_cursor(self.enter_serial, None, 0, 0);
    }

    fn show(&mut self) {
        self.game.pointer.set_cursor(self.enter_serial, Some(&self.cursor), 4, 4);
    }

    fn request_lock(&mut self) -> ZwpLockedPointerV1 {
        let constraints: ZwpPointerConstraintsV1 = self.game.client.bind();
        let (surface, pointer, handle) = (&self.game.surface, &self.game.pointer, self.game.client.handle());
        constraints.lock_pointer(surface, pointer, None, Lifetime::Persistent, &handle, Recorded)
    }

    fn lock_then_hide_then_show(&mut self) -> ZwpLockedPointerV1 {
        let lock = self.request_lock();
        self.hide();
        self.show();
        self.game.settle();
        lock
    }

    fn assert_app_shape(&mut self, shape: &str) {
        self.game.settle();
        self.game.run(&format!(r#"local shape = seat().pointer.cursor.app_shape assert(shape == "{shape}", shape)"#));
        let compositor = &self.game.session.server.hazel.compositor;
        let output = compositor.space.outputs().next().expect("an output");
        assert_eq!(compositor.pointer_surfaces_on(output).count(), usize::from(shape == "surface"));
    }
}

#[test]
fn a_cursor_hidden_with_a_lock_stays_hidden_until_the_lock_ends() {
    let mut playing = CursorGame::showing_its_own_cursor("cursor-game");
    playing.assert_app_shape("surface");
    let lock = playing.lock_then_hide_then_show();
    playing.assert_app_shape("none");
    lock.destroy();
    playing.assert_app_shape("surface");
    playing.game.run(r#"assert(table.concat(shapes, " ") == "surface none surface", table.concat(shapes, " "))"#);
}

#[test]
fn a_lock_without_a_hidden_cursor_keeps_it_drawn() {
    let mut playing = CursorGame::showing_its_own_cursor("cursor-slider");
    playing.request_lock();
    playing.show();
    playing.assert_app_shape("surface");
}

#[test]
fn a_cursor_shown_again_before_the_lock_is_drawn_under_it() {
    let mut playing = CursorGame::showing_its_own_cursor("cursor-shown-before");
    playing.hide();
    playing.show();
    playing.request_lock();
    playing.assert_app_shape("surface");
}

#[test]
fn a_cursor_hidden_before_the_lock_stays_hidden_under_it() {
    let mut playing = CursorGame::showing_its_own_cursor("cursor-hidden-before");
    playing.hide();
    playing.assert_app_shape("none");
    playing.request_lock();
    playing.show();
    playing.assert_app_shape("none");
}

#[test]
fn a_confined_pointer_shows_whatever_the_app_asked_for_last() {
    let mut playing = CursorGame::showing_its_own_cursor("cursor-confined");
    playing.game.confine();
    playing.hide();
    playing.show();
    playing.assert_app_shape("surface");
}

#[test]
fn a_new_lock_forgets_what_the_last_one_hid() {
    let mut playing = CursorGame::showing_its_own_cursor("cursor-second-lock");
    playing.lock_then_hide_then_show().destroy();
    playing.request_lock();
    playing.assert_app_shape("surface");
}

#[test]
fn a_lock_that_is_off_without_focus_hides_the_cursor_only_while_on() {
    let mut playing = CursorGame::showing_its_own_cursor("cursor-unfocused");
    playing.lock_then_hide_then_show();
    playing.game.run(UNFOCUS);
    playing.assert_app_shape("surface");
    playing.game.run(FOCUS);
    playing.assert_app_shape("none");
}

#[test]
fn a_cursor_set_after_the_pointer_comes_back_is_drawn_under_the_same_lock() {
    let mut playing = CursorGame::showing_its_own_cursor("cursor-reentered");
    playing.lock_then_hide_then_show();
    playing.game.run(UNFOCUS);
    playing.game.run("seat().pointer.position = Point(600, 600)");
    playing.game.run("seat().pointer.position = Point(150, 150)");
    playing.enter_serial = playing.game.client.latest_serial("wl_pointer.Enter");
    playing.show();
    playing.game.run(FOCUS);
    assert!(playing.game.client.has_received("zwp_locked_pointer_v1.Locked"));
    playing.assert_app_shape("surface");
}

#[test]
fn a_shape_asked_for_after_hiding_under_a_lock_is_not_drawn_either() {
    let mut playing = CursorGame::showing_its_own_cursor("cursor-shape");
    let manager: WpCursorShapeManagerV1 = playing.game.client.bind();
    let device = manager.get_pointer(&playing.game.pointer, &playing.game.client.handle(), Recorded);
    playing.request_lock();
    playing.hide();
    device.set_shape(playing.enter_serial, Shape::Text);
    playing.assert_app_shape("none");
}

#[test]
fn taking_and_releasing_a_lock_sends_no_pointer_enter_or_leave() {
    let mut playing = CursorGame::showing_its_own_cursor("cursor-no-reenter");
    playing.game.client.client.received.clear();
    let lock = playing.lock_then_hide_then_show();
    playing.game.run("seat().pointer.position = Point(160, 160)");
    assert!(playing.game.client.has_received("zwp_locked_pointer_v1.Locked"));
    lock.destroy();
    playing.game.settle();
    assert!(!playing.game.client.has_received("wl_pointer.Enter"));
    assert!(!playing.game.client.has_received("wl_pointer.Leave"));
}
