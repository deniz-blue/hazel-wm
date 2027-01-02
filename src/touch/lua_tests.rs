use wayland_client::protocol::wl_seat::WlSeat;
use wayland_protocols::{
    ext::session_lock::v1::client::ext_session_lock_manager_v1::ExtSessionLockManagerV1,
    xdg::shell::client::xdg_toplevel::{ResizeEdge, XdgToplevel},
};

use super::fake_touchscreen::SECOND_GLASS;
use crate::{
    compositor::headless_session::{Recorded, TestConnection},
    lua::tests::session::{HANDLES, Session},
};

const SETUP: &str = r##"
log = {}
function note(text) log[#log + 1] = text end
function watch(target, name)
    for _, event in ipairs { "touch_down", "touch_move", "touch_up", "touch_cancel" } do
        target:on(event, function() note(name .. ":" .. event:sub(7)) end)
    end
end
function box(rect, z) local made = DrawableRect { rect = rect, color = "#ffffff", z = z } output().drawables:add(made) return made end
function touchscreen() return wm.input.devices:find(function(device) return device.capabilities:has("touch") end) end
function near(point, x, y) return math.abs(point.x - x) < 0.01 and math.abs(point.y - y) < 0.01 end
"##;

struct Touched {
    session: Session,
    client: TestConnection,
    seat: WlSeat,
    toplevel: XdgToplevel,
}

impl Touched {
    fn with_a_window(name: &str) -> Self {
        let mut session = Session::start(name);
        session.server.plug_in_touchscreen();
        session.run(HANDLES);
        session.run(SETUP);
        let mut client = session.server.connect();
        let seat: WlSeat = client.bind();
        seat.get_touch(&client.handle(), Recorded);
        let (_, _, toplevel) = client.map_toplevel(&mut session.server, (400, 300));
        session.run("window().box.position = Point(100, 100)");
        client.roundtrip(&mut session.server).unwrap();
        Self { session, client, seat, toplevel }
    }

    fn down(&mut self, finger: u32, x: f64, y: f64) {
        self.session.server.put_finger_down(finger, x / 1280.0, y / 720.0);
    }

    fn slide(&mut self, finger: u32, x: f64, y: f64) {
        self.session.server.slide_finger(finger, x / 1280.0, y / 720.0);
    }

    fn lift(&mut self, finger: u32) {
        self.session.server.lift_finger(finger);
    }

    fn app_heard(&mut self) -> Vec<String> {
        self.client.roundtrip(&mut self.session.server).unwrap();
        let heard = self.client.client.received.iter().filter_map(|event| event.strip_prefix("wl_touch."));
        let heard = heard.map(|event| event.split([' ', '{']).next().unwrap_or(event).to_owned()).filter(|event| event != "Frame").collect();
        self.client.client.received.retain(|event| !event.starts_with("wl_touch."));
        heard
    }

    fn serial_of_the_last_touch(&mut self) -> u32 {
        self.client.roundtrip(&mut self.session.server).unwrap();
        self.client.latest_serial("wl_touch.Down")
    }

    fn ask_to_move(&mut self, serial: u32) {
        self.toplevel._move(&self.seat, serial);
        self.client.roundtrip(&mut self.session.server).unwrap();
    }

    fn assert_log(&mut self, expected: &[&str]) {
        let expected = expected.iter().map(|entry| format!("{entry:?}")).collect::<Vec<_>>().join(", ");
        self.session.run(&format!(
            "local expected = {{ {expected} }} assert(#log == #expected, table.concat(log, ' ')) for i, entry in ipairs(expected) do assert(log[i] == entry, table.concat(log, ' ')) end log = {{}}"
        ));
    }

    fn assert_window_at(&mut self, x: i32, y: i32) {
        self.session.run(&format!("local at = window().box.position:now() assert(near(at, {x}, {y}), tostring(at))"));
    }
}

#[test]
fn a_finger_keeps_its_number_until_it_lifts_and_says_where_it_is_on_the_screen() {
    let mut touched = Touched::with_a_window("touch-fields");
    touched.session.run(
        r#"
        output().area = Rect(1000, 0, 2560, 1440)
        seen = {}
        for _, name in ipairs { "touch_down", "touch_move", "touch_up" } do
            wm.input:on(name, function(event)
                assert(event.seat == seat() and event.device == touchscreen())
                assert(math.type(event.time) == "integer")
                assert(not event.modifiers.shift and event.locks ~= nil)
                seen[#seen + 1] = event
            end)
        end
        "#,
    );

    touched.down(0, 200.0, 100.0);
    touched.slide(0, 300.0, 150.0);
    touched.lift(0);
    touched.down(0, 200.0, 100.0);

    touched.session.run(
        r"
        local down, move, up, again = table.unpack(seen)
        assert(near(down.position, 1400, 200) and near(down.output_position, 200, 100), tostring(down.position))
        assert(near(move.position, 1600, 300) and near(move.output_position, 300, 150), tostring(move.position))
        assert(near(up.position, 1600, 300) and near(up.output_position, 300, 150), tostring(up.position))
        assert(down.finger == move.finger and move.finger == up.finger and again.finger ~= down.finger)
        ",
    );
}

#[test]
fn a_prevented_touch_down_keeps_the_whole_finger_from_the_app() {
    let mut touched = Touched::with_a_window("touch-prevent-down");
    touched.session.run(r#"wm.input:on("touch_down", function(event) if event.position.x < 300 then event:prevent_default() end end)"#);

    touched.down(0, 200.0, 200.0);
    touched.slide(0, 250.0, 200.0);
    assert_eq!(touched.app_heard(), [""; 0]);
    touched.session.run("assert(seat():focused('window') == nil)");

    touched.down(1, 350.0, 200.0);
    touched.lift(0);
    assert_eq!(touched.app_heard(), ["Down"]);
    touched.session.run("assert(seat():focused('window') == window())");
    touched.lift(1);
    assert_eq!(touched.app_heard(), ["Up"]);
}

#[test]
fn a_prevented_move_stays_from_the_app_and_a_lift_or_cancel_cannot_be_prevented() {
    let mut touched = Touched::with_a_window("touch-prevent-rest");
    touched.session.run(
        r#"
        wm.input:on("touch_move", function(event) if near(event.position, 250, 200) then event:prevent_default() end end)
        wm.input:on("touch_up", function(event) event:prevent_default() end)
        wm.input:on("touch_cancel", function(event) event:prevent_default() end)
        "#,
    );

    touched.down(0, 200.0, 200.0);
    touched.slide(0, 250.0, 200.0);
    touched.slide(0, 260.0, 200.0);
    touched.lift(0);
    assert_eq!(touched.app_heard(), ["Down", "Motion", "Up"]);

    touched.down(1, 200.0, 200.0);
    touched.session.server.cancel_finger(1);
    assert_eq!(touched.app_heard(), ["Down", "Motion", "Cancel"]);
}

#[test]
fn a_finger_stays_with_the_drawables_it_went_down_on_and_the_front_one_hears_first() {
    let mut touched = Touched::with_a_window("touch-drawables");
    touched.session.run(
        r#"
        back = box(Rect(0, 0, 600, 500), 0)
        front = box(Rect(150, 150, 100, 100), 1)
        watch(back, "back") watch(front, "front") watch(wm.input, "input")
        "#,
    );
    touched.session.server.turn();

    touched.down(0, 200.0, 200.0);
    touched.slide(0, 700.0, 600.0);
    touched.lift(0);
    touched.assert_log(&["front:down", "back:down", "input:down", "front:move", "back:move", "input:move", "front:up", "back:up", "input:up"]);

    touched.down(1, 700.0, 600.0);
    touched.slide(1, 200.0, 200.0);
    touched.lift(1);
    touched.assert_log(&["input:down", "input:move", "input:up"]);
}

#[test]
fn a_drawable_that_prevents_the_down_keeps_the_finger_from_those_behind_and_the_app() {
    let mut touched = Touched::with_a_window("touch-drawable-prevents");
    touched.session.run(
        r#"
        back = box(Rect(0, 0, 600, 500), 0)
        front = box(Rect(150, 150, 100, 100), 1)
        watch(back, "back") watch(front, "front") watch(wm.input, "input")
        front:on("touch_down", function(event) event:prevent_default() end)
        "#,
    );
    touched.session.server.turn();

    touched.down(0, 200.0, 200.0);
    touched.slide(0, 220.0, 200.0);
    touched.lift(0);

    touched.assert_log(&["front:down", "input:down", "front:move", "input:move", "front:up", "input:up"]);
    assert_eq!(touched.app_heard(), [""; 0]);
}

#[test]
fn a_drawable_that_prevents_a_lift_does_not_leave_the_ones_behind_with_a_finger_down() {
    let mut touched = Touched::with_a_window("touch-drawable-up");
    touched.session.run(
        r#"
        back = box(Rect(0, 0, 600, 500), 0)
        front = box(Rect(150, 150, 100, 100), 1)
        watch(back, "back")
        front:on("touch_up", function(event) event:prevent_default() end)
        "#,
    );
    touched.session.server.turn();

    touched.down(0, 200.0, 200.0);
    touched.lift(0);

    touched.assert_log(&["back:down", "back:up"]);
    assert_eq!(touched.app_heard(), ["Down", "Up"]);
}

#[test]
fn touch_makes_no_pointer_events_and_leaves_the_pointer_where_it_was() {
    let mut touched = Touched::with_a_window("touch-no-pointer");
    touched.session.run(
        r#"
        pointed = box(Rect(0, 0, 600, 500), 0)
        for _, name in ipairs { "pointer_enter", "pointer_leave", "pointer_move", "pointer_button", "pointer_scroll" } do
            pointed:on(name, function() note(name) end)
        end
        for _, name in ipairs { "pointer_move", "pointer_button", "pointer_scroll" } do
            wm.input:on(name, function() note(name) end)
        end
        "#,
    );
    touched.session.server.turn();
    touched.session.run("log = {} before = seat().pointer.position:now()");

    touched.down(0, 200.0, 200.0);
    touched.slide(0, 300.0, 200.0);
    touched.lift(0);
    touched.session.server.turn();

    touched.assert_log(&[]);
    touched.session.run("local at = seat().pointer.position:now() assert(near(at, before.x, before.y), tostring(before) .. ' -> ' .. tostring(at))");
    touched.session.run("assert(#seat().pointer.buttons:to_list() == 0, 'buttons held')");
}

#[test]
fn a_finger_that_is_taken_away_is_cancelled_for_lua_and_the_app() {
    type Interrupt = fn(&mut Touched);
    let interrupts: [(&str, Interrupt); 4] = [
        ("cancel", |touched| touched.session.server.cancel_finger(0)),
        ("unplug", |touched| touched.session.server.unplug_touchscreen()),
        ("seat", |touched| touched.session.run("touchscreen():set_seat('other')")),
        ("lock", |touched| {
            let manager: ExtSessionLockManagerV1 = touched.client.bind();
            let _lock = manager.lock(&touched.client.handle(), Recorded);
            touched.client.roundtrip(&mut touched.session.server).unwrap();
        }),
    ];
    for (name, interrupt) in interrupts {
        let mut touched = Touched::with_a_window(&format!("touch-cancel-{name}"));
        touched.session.run(r#"pressed = box(Rect(0, 0, 600, 500), 0) watch(pressed, "box") watch(wm.input, "input")"#);
        touched.session.server.turn();
        touched.down(0, 200.0, 200.0);

        interrupt(&mut touched);
        touched.slide(0, 220.0, 200.0);
        touched.lift(0);

        touched.assert_log(&["box:down", "input:down", "box:cancel", "input:cancel"]);
        assert_eq!(touched.app_heard(), ["Down", "Motion", "Cancel"], "{name}");
    }
}

#[test]
fn two_touchscreens_keep_their_fingers_apart() {
    let mut touched = Touched::with_a_window("touch-two-screens");
    touched.session.server.plug_in_glass(SECOND_GLASS);
    touched.session.run(
        r#"
        seen = {}
        for _, name in ipairs { "touch_down", "touch_up" } do
            wm.input:on(name, function(event) seen[#seen + 1] = { finger = event.finger, device = event.device.id } end)
        end
        "#,
    );

    touched.down(0, 200.0, 200.0);
    touched.session.server.put_finger_down_on(SECOND_GLASS, 0, 300.0 / 1280.0, 200.0 / 720.0);
    touched.client.roundtrip(&mut touched.session.server).unwrap();
    assert!(touched.client.has_received("id: 0,") && touched.client.has_received("id: 1,"), "{:?}", touched.client.client.received);
    assert_eq!(touched.app_heard(), ["Down", "Down"]);

    touched.session.server.lift_finger_from(SECOND_GLASS, 0);
    assert_eq!(touched.app_heard(), ["Up"]);
    touched.lift(0);
    assert_eq!(touched.app_heard(), ["Up"]);
    touched.session.run(
        r"
        local first, second, second_up, first_up = table.unpack(seen)
        assert(first.finger ~= second.finger and first.device ~= second.device)
        assert(second_up.finger == second.finger and first_up.finger == first.finger)
        ",
    );
}

#[test]
fn unplugging_one_of_two_touchscreens_cancels_the_finger_on_it() {
    let mut touched = Touched::with_a_window("touch-unplug-one");
    touched.session.server.plug_in_glass(SECOND_GLASS);
    touched.session.run(r#"watch(wm.input, "input")"#);
    touched.down(0, 200.0, 200.0);

    touched.session.server.unplug_touchscreen();

    touched.assert_log(&["input:down", "input:cancel"]);
    assert_eq!(touched.app_heard(), ["Down", "Motion", "Cancel"]);
    touched.session.run("assert(seat():focused('window') == window() and touchscreen() ~= nil)");
}

#[test]
fn a_touchscreen_can_be_given_its_monitor() {
    let mut touched = Touched::with_a_window("touch-output");
    touched.session.server.add_output("virt-2", 800, 600);
    touched.session.run(
        r#"
        second = wm.outputs:name("virt-2")
        wm.input:on("touch_down", function(event) at = event.position end)
        function lands_on(screen) return screen.area():contains(at) end
        assert(touchscreen().output == nil)
        "#,
    );
    touched.down(0, 640.0, 360.0);
    touched.session.run("assert(lands_on(output()), tostring(at))");
    touched.lift(0);

    touched.session.run("touchscreen().output = second assert(touchscreen().output == second)");
    touched.down(0, 640.0, 360.0);
    touched.session.run("assert(lands_on(second), tostring(at))");
    touched.lift(0);

    touched.session.run("second.ignored = true assert(touchscreen().output == nil)");
    touched.down(0, 640.0, 360.0);
    touched.session.run("assert(lands_on(output()), tostring(at))");
    touched.lift(0);

    touched.session.run(
        r#"
        second.ignored = false
        touchscreen().output = nil
        assert(touchscreen().output == nil)
        local keyboard = wm.input.devices:find(function(device) return device.capabilities:has("keyboard") end)
        local ok, message = pcall(function() keyboard.output = second end)
        assert(not ok and tostring(message):find("not a touchscreen"), tostring(message))
        "#,
    );
}

#[test]
fn a_config_can_choose_the_monitor_whether_it_or_the_touchscreen_shows_up_first() {
    let mut touched = Touched::with_a_window("touch-output-config");
    let chooses = r#"
    local function use_second()
        local screen = wm.outputs:name("virt-2")
        if not screen then return end
        for _, device in ipairs(wm.input.devices) do
            if device.capabilities:has("touch") then device.output = screen end
        end
    end
    wm.input:on("new_device", use_second)
    wm.outputs:on("added", use_second)
    "#;
    let assert_chosen = |session: &mut Session, expected: &str| {
        session.run(SETUP);
        session.run(&format!("local chosen = touchscreen().output assert(tostring(chosen and chosen.name) == '{expected}', tostring(chosen))"));
    };

    touched.session.write_config_file("main.lua", chooses);
    touched.session.reload();
    assert_chosen(&mut touched.session, "nil");
    touched.session.server.add_output("virt-2", 800, 600);
    touched.session.server.turn();
    assert_chosen(&mut touched.session, "virt-2");
    touched.session.reload();
    assert_chosen(&mut touched.session, "virt-2");

    touched.session.write_config_file("main.lua", "");
    touched.session.reload();
    assert_chosen(&mut touched.session, "nil");
}

#[test]
fn a_move_the_app_asks_for_with_a_finger_follows_that_finger() {
    let mut touched = Touched::with_a_window("touch-move");
    touched.session.run(
        r#"
        watch(wm.input, "input")
        window():on("move_request", function(request)
            assert(request.pointer == nil and request.seat == seat())
            asked_by = request.finger
        end)
        wm.input:on("touch_down", function(event) finger = event.finger end)
        "#,
    );

    touched.down(0, 200.0, 120.0);
    let serial = touched.serial_of_the_last_touch();
    touched.ask_to_move(serial);
    touched.session.run("assert(asked_by ~= nil and asked_by == finger)");
    assert_eq!(touched.app_heard(), ["Down", "Motion", "Cancel"]);

    touched.slide(0, 260.0, 170.0);
    touched.assert_window_at(160, 150);
    touched.lift(0);
    assert_eq!(touched.app_heard(), [""; 0]);
    touched.assert_log(&["input:down", "input:move", "input:up"]);

    touched.down(0, 300.0, 300.0);
    touched.slide(0, 400.0, 400.0);
    touched.assert_window_at(160, 150);
    assert_eq!(touched.app_heard(), ["Down", "Motion"]);
}

#[test]
fn only_the_finger_that_asked_drags_the_window() {
    let mut touched = Touched::with_a_window("touch-move-second");

    touched.down(0, 300.0, 300.0);
    touched.down(1, 200.0, 120.0);
    let serial = touched.serial_of_the_last_touch();
    touched.ask_to_move(serial);
    touched.slide(0, 350.0, 350.0);
    touched.assert_window_at(100, 100);
    touched.slide(1, 220.0, 130.0);
    touched.assert_window_at(120, 110);
    touched.lift(0);
    touched.slide(1, 240.0, 140.0);
    touched.assert_window_at(140, 120);

    assert_eq!(touched.app_heard(), ["Down", "Down", "Motion", "Motion", "Cancel"]);
}

#[test]
fn a_drag_ends_when_the_finger_is_cancelled_and_a_prevented_move_event_holds_it_still() {
    let mut touched = Touched::with_a_window("touch-move-cancel");
    touched.session.run(r#"wm.input:on("touch_move", function(event) if held_still then event:prevent_default() end end)"#);
    touched.down(0, 200.0, 120.0);
    let serial = touched.serial_of_the_last_touch();
    touched.ask_to_move(serial);

    touched.session.run("held_still = true");
    touched.slide(0, 260.0, 170.0);
    touched.assert_window_at(100, 100);
    touched.session.run("held_still = false");
    touched.slide(0, 250.0, 150.0);
    touched.assert_window_at(150, 130);

    touched.session.server.cancel_finger(0);
    touched.slide(0, 300.0, 300.0);
    touched.assert_window_at(150, 130);
}

#[test]
fn a_prevented_move_request_leaves_the_finger_with_the_app() {
    let mut touched = Touched::with_a_window("touch-move-prevented");
    touched.session.run(r#"window():on("move_request", function(request) request:prevent_default() end)"#);
    touched.down(0, 200.0, 120.0);
    let serial = touched.serial_of_the_last_touch();
    touched.ask_to_move(serial);

    touched.slide(0, 260.0, 170.0);
    touched.lift(0);

    touched.assert_window_at(100, 100);
    assert_eq!(touched.app_heard(), ["Down", "Motion", "Up"]);
}

#[test]
fn a_move_asked_for_after_the_finger_lifted_is_ignored() {
    let mut touched = Touched::with_a_window("touch-move-late");
    touched.session.run(r#"window():on("move_request", function() asked = true end)"#);
    touched.down(0, 200.0, 120.0);
    let serial = touched.serial_of_the_last_touch();
    touched.lift(0);

    touched.ask_to_move(serial);

    touched.session.run("assert(not asked)");
}

#[test]
fn a_resize_the_app_asks_for_with_a_finger_follows_it_until_it_lifts() {
    let mut touched = Touched::with_a_window("touch-resize");
    touched.session.run(r#"window():on("resize_request", function(request) assert(request.finger and not request.pointer) end)"#);
    touched.down(0, 490.0, 390.0);
    let serial = touched.serial_of_the_last_touch();

    touched.toplevel.resize(&touched.seat, serial, ResizeEdge::BottomRight);
    touched.client.roundtrip(&mut touched.session.server).unwrap();
    assert!(touched.client.has_received("states: [3, 0, 0, 0]"), "{:?}", touched.client.client.received);
    touched.slide(0, 530.0, 420.0);
    touched.client.roundtrip(&mut touched.session.server).unwrap();
    assert!(touched.client.has_received("xdg_toplevel.Configure { width: 440, height: 330, states: [3, 0, 0, 0]"), "{:?}", touched.client.client.received);

    touched.lift(0);
    touched.client.roundtrip(&mut touched.session.server).unwrap();
    assert!(touched.client.has_received("xdg_toplevel.Configure { width: 440, height: 330, states: [] }"), "{:?}", touched.client.client.received);
}
