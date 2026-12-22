use wayland_client::protocol::{wl_pointer::WlPointer, wl_seat::WlSeat, wl_surface::WlSurface};
use wayland_protocols::wp::pointer_constraints::zv1::client::{
    zwp_confined_pointer_v1::ZwpConfinedPointerV1,
    zwp_locked_pointer_v1::ZwpLockedPointerV1,
    zwp_pointer_constraints_v1::{Lifetime, ZwpPointerConstraintsV1},
};

use crate::compositor::headless_session::{Recorded, TestConnection};
use crate::lua::tests::session::{HANDLES, Session};

const REFUSE_EVERY_CONSTRAINT: &str = r#"wm.input:on("pointer_constraint", function(constraint) constraint:prevent_default() end)"#;
const KEEP_THE_CONSTRAINT: &str = r#"wm.input:on("pointer_constraint", function(constraint) kept = constraint end)"#;
pub(super) const FOCUS: &str = "seat():focus(window())";
pub(super) const UNFOCUS: &str = "seat():focus(nil)";

pub(super) struct Game {
    pub session: Session,
    pub client: TestConnection,
    pub surface: WlSurface,
    pub pointer: WlPointer,
}

impl Game {
    pub fn under_the_pointer(name: &str, config: &str) -> Self {
        let mut session = Session::start(name);
        session.write_config_file("main.lua", config);
        session.reload();
        let mut client = session.server.connect();
        let seat: WlSeat = client.bind();
        let pointer = seat.get_pointer(&client.handle(), Recorded);
        let (surface, _, _) = client.map_toplevel(&mut session.server, (200, 150));
        session.run(HANDLES);
        session.run("window().box.position = Point(100, 100) seat().pointer.position = Point(150, 150)");
        client.roundtrip(&mut session.server).expect("enter");
        Self { session, client, surface, pointer }
    }

    pub fn lock(&mut self, lifetime: Lifetime) -> ZwpLockedPointerV1 {
        let constraints: ZwpPointerConstraintsV1 = self.client.bind();
        let lock = constraints.lock_pointer(&self.surface, &self.pointer, None, lifetime, &self.client.handle(), Recorded);
        self.settle();
        lock
    }

    pub fn confine(&mut self) -> ZwpConfinedPointerV1 {
        let constraints: ZwpPointerConstraintsV1 = self.client.bind();
        let confinement = constraints.confine_pointer(&self.surface, &self.pointer, None, Lifetime::Persistent, &self.client.handle(), Recorded);
        self.settle();
        confinement
    }

    pub fn run(&mut self, code: &str) {
        self.session.run(code);
        self.settle();
    }

    pub fn settle(&mut self) {
        self.client.roundtrip(&mut self.session.server).expect("roundtrip");
    }

    fn was_told(&mut self, event: &str) -> bool {
        let told = self.client.has_received(event);
        self.client.client.received.clear();
        told
    }

    fn assert_pointer_after_moving_to(&mut self, target: (i32, i32), expected: (f64, f64)) {
        self.run(&format!("seat().pointer.position = Point({}, {})", target.0, target.1));
        let (x, y) = expected;
        self.run(&format!("local at = seat().pointer.position:now() assert(math.abs(at.x - {x}) < 0.01 and math.abs(at.y - {y}) < 0.01, tostring(at))"));
    }
}

#[test]
fn a_lock_from_the_focused_window_under_the_pointer_needs_no_handler() {
    let mut game = Game::under_the_pointer("lock-default", "");
    game.run(FOCUS);
    game.lock(Lifetime::Persistent);
    assert!(game.was_told("zwp_locked_pointer_v1.Locked"));
    game.assert_pointer_after_moving_to((600, 600), (150.0, 150.0));
}

#[test]
fn a_confinement_needs_no_handler_either() {
    let mut game = Game::under_the_pointer("confine-default", "");
    game.run(FOCUS);
    game.confine();
    assert!(game.was_told("zwp_confined_pointer_v1.Confined"));
    game.assert_pointer_after_moving_to((600, 180), (300.0, 180.0));
}

#[test]
fn a_lock_asked_for_without_focus_applies_once_the_window_is_focused() {
    let mut game = Game::under_the_pointer("lock-later", "");
    game.lock(Lifetime::Persistent);
    assert!(!game.was_told("zwp_locked_pointer_v1.Locked"));
    game.run(FOCUS);
    assert!(game.was_told("zwp_locked_pointer_v1.Locked"));
}

#[test]
fn a_persistent_lock_follows_keyboard_focus() {
    let mut game = Game::under_the_pointer("lock-focus", "");
    game.run(FOCUS);
    game.lock(Lifetime::Persistent);
    game.client.client.received.clear();
    game.run(UNFOCUS);
    assert!(game.was_told("zwp_locked_pointer_v1.Unlocked"));
    game.assert_pointer_after_moving_to((160, 150), (160.0, 150.0));
    game.run(FOCUS);
    assert!(game.was_told("zwp_locked_pointer_v1.Locked"));
}

#[test]
fn a_handler_can_refuse_a_lock() {
    let mut game = Game::under_the_pointer("lock-refused", REFUSE_EVERY_CONSTRAINT);
    game.run(FOCUS);
    game.lock(Lifetime::Persistent);
    assert!(!game.was_told("zwp_locked_pointer_v1.Locked"));
    game.assert_pointer_after_moving_to((600, 600), (600.0, 600.0));
}

#[test]
fn a_new_request_is_not_refused_by_the_refusal_of_the_last_one() {
    let mut game = Game::under_the_pointer("lock-again", "");
    game.run(FOCUS);
    game.run(r#"refusal = wm.input:on("pointer_constraint", function(constraint) constraint:prevent_default() end)"#);
    let refused = game.lock(Lifetime::Persistent);
    refused.destroy();
    game.run("refusal()");
    game.lock(Lifetime::Persistent);
    assert!(game.was_told("zwp_locked_pointer_v1.Locked"));
}

#[test]
fn a_lock_the_config_deactivates_stays_off() {
    let mut game = Game::under_the_pointer("lock-released", KEEP_THE_CONSTRAINT);
    game.run(FOCUS);
    game.lock(Lifetime::Persistent);
    game.client.client.received.clear();
    game.run("kept:deactivate()");
    assert!(game.was_told("zwp_locked_pointer_v1.Unlocked"));
    game.run("seat().pointer.position = Point(160, 150)");
    assert!(!game.was_told("zwp_locked_pointer_v1.Locked"));
    game.run("kept:activate()");
    assert!(game.was_told("zwp_locked_pointer_v1.Locked"));
}
