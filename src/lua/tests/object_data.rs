use std::{
    fs,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1};

use crate::core::headless_session::{HeadlessHazel, Recorded, TestConnection};

const PATIENCE: Duration = Duration::from_secs(5);

struct Session {
    server: HeadlessHazel,
    dir: PathBuf,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl Session {
    fn start(name: &str) -> Self {
        let mut server = HeadlessHazel::start();
        server.plug_in_keyboard_and_pointer();
        server.add_output("virt-1", 1280, 720);
        let dir = std::env::temp_dir().join(format!("hazel-data-test-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).expect("config dir");
        fs::write(dir.join("main.lua"), "").expect("main.lua");
        let mut session = Self { server, dir };
        session.reload();
        session
    }

    fn reload(&mut self) {
        let dir = self.dir.clone();
        self.server.execute(|hazel| hazel.load_lua_from(Ok(dir)));
        self.server.turn();
    }

    fn client_with_window(&mut self) -> TestConnection {
        let mut client = self.server.connect();
        client.map_window(&mut self.server, (200, 150));
        client
    }

    fn client_with_layer(&mut self) -> TestConnection {
        let mut client = self.server.connect();
        let compositor: wayland_client::protocol::wl_compositor::WlCompositor = client.bind();
        let shell: ZwlrLayerShellV1 = client.bind();
        let surface = compositor.create_surface(&client.handle(), Recorded);
        let layer = shell.get_layer_surface(&surface, None, Layer::Top, "bar".to_owned(), &client.handle(), Recorded);
        layer.set_size(200, 30);
        surface.commit();
        client.roundtrip(&mut self.server).expect("layer");
        client
    }

    fn evaluate(&mut self, code: &str) -> mlua::Result<bool> {
        let lua = self.server.hazel.lua.lua.clone();
        self.server.execute(|_| lua.load(code).eval::<Option<bool>>()).map(|answer| answer.unwrap_or(false))
    }

    fn run(&mut self, code: &str) {
        if let Err(error) = self.evaluate(code) {
            panic!("{code}\n{error}");
        }
        self.assert_no_lua_errors();
    }

    fn turn_until(&mut self, condition: &str) {
        let end = Instant::now() + PATIENCE;
        while !self.evaluate(&format!("return {condition}")).expect("condition") {
            assert!(Instant::now() < end, "never true: {condition}");
            self.server.turn();
            thread::sleep(Duration::from_millis(5));
        }
        self.assert_no_lua_errors();
    }

    fn assert_no_lua_errors(&self) {
        if let Err(report) = self.server.hazel.compositor.lua_errors.borrow().report(Instant::now()) {
            panic!("{report}");
        }
    }
}

const HANDLES: &str = r#"
function window() return wm.windows:get(1) end
function layer() return wm.layers:get(1) end
function output() return wm.outputs:name("virt-1") end
function seat() return wm.input.seats:default() end
function device() return wm.input.devices:get(1) end
"#;

#[test]
fn wm_data_survives_a_reload_and_wm_store_is_gone() {
    let mut session = Session::start("global");
    session.run(r"wm.data.count = 3; wm.data.nested = { place = Point(1, 2) }");
    session.reload();
    session.run("assert(wm.data.count == 3 and wm.data.nested.place.x == 1 and wm.data.nested.place.y == 2)");
    let error = session.evaluate("return wm.store").unwrap_err().to_string();
    assert!(error.contains("Wm has no field \"store\""), "{error}");
}

#[test]
fn the_data_of_each_kind_of_object_survives_a_reload() {
    let mut session = Session::start("kinds");
    let _window = session.client_with_window();
    let _layer = session.client_with_layer();
    session.run(HANDLES);
    session.run(
        r#"
        for _, object in ipairs({ window(), layer(), output(), seat(), device() }) do
            assert(object.data == object.data)
            object.data.mark = tostring(object)
        end
        wm.data.process = Process.spawn("sleep", { "30" }, { survives_reload = true })
        wm.data.process.data.mark = "sleeper"
        "#,
    );
    session.reload();
    session.run(HANDLES);
    session.run(
        r#"
        for _, object in ipairs({ window(), layer(), output(), seat(), device() }) do
            assert(object.data.mark == tostring(object), tostring(object))
        end
        assert(wm.data.process.data.mark == "sleeper")
        assert(wm.data.process:kill())
        "#,
    );
    session.turn_until("wm.data.process.data == nil");
}

#[test]
fn data_dies_with_its_window_and_layer_after_their_closed_handlers() {
    let mut session = Session::start("closing");
    let window = session.client_with_window();
    let layer = session.client_with_layer();
    session.run(HANDLES);
    session.run(
        r#"
        held = { window = window(), layer = layer() }
        held.window.data.mark = "window"
        held.window:on("closed", function(closing) wm.data.window_mark = closing.data.mark end)
        held.layer:on("closed", function(closing) closing.data.seen = true; wm.data.layer_seen = closing.data.seen end)
        "#,
    );
    drop(window);
    drop(layer);
    session.turn_until("held.window.data == nil and held.layer.data == nil");
    session.run(r#"assert(wm.data.window_mark == "window" and wm.data.layer_seen)"#);
}

#[test]
fn an_unplugged_output_loses_its_data() {
    let mut session = Session::start("unplug");
    session.server.add_output("virt-2", 800, 600);
    session.run(
        r#"
        held = wm.outputs:name("virt-2")
        held.data.mark = "second"
        wm.outputs:on("removed", function(gone) wm.data.removed_mark = gone.data.mark end)
        held:remove()
        assert(held.data == nil)
        assert(wm.data.removed_mark == "second")
        assert(next(wm.outputs:add_virtual("virt-2", Size(800, 600)).data) == nil)
        "#,
    );
}

#[test]
fn an_exit_callback_can_still_read_the_data_of_its_process() {
    let mut session = Session::start("exit");
    session.run(
        r#"
        held = Process.spawn("sh", { "-c", "echo line" }, {
            on_stdout = function() wm.data.during_output = held.data ~= nil end,
            on_exit = function() wm.data.at_exit = held.data.mark end,
        })
        held.data.mark = "done"
        "#,
    );
    session.turn_until("wm.data.at_exit == 'done'");
    session.run("assert(wm.data.during_output); assert(held.data == nil)");
}

#[test]
fn references_to_objects_survive_a_reload_and_read_nil_once_they_are_gone() {
    let mut session = Session::start("references");
    let _first = session.client_with_window();
    let second = session.client_with_window();
    session.run(HANDLES);
    session.run(
        r#"
        local first, second = wm.windows:get(1), wm.windows:get(2)
        wm.data.ids = { first.id, second.id }
        wm.data.windows = { first, second }
        wm.data.others = { output = output(), seat = seat(), device = device() }
        first.data.partner = second
        second.data.partner = first
        wm.data.doomed = Process.spawn("sleep", { "30" }, { on_exit = function() end })
        "#,
    );
    session.reload();
    session.run(HANDLES);
    session.run(
        r"
        local first, second = wm.data.windows[1], wm.data.windows[2]
        assert(first.id == wm.data.ids[1] and second.id == wm.data.ids[2])
        assert(first.data.partner == second and second.data.partner == first)
        assert(wm.data.others.output == output() and wm.data.others.seat == seat() and wm.data.others.device == device())
        assert(wm.data.doomed == nil)
        held = { first = first, second = second }
        ",
    );
    drop(second);
    session.turn_until("held.second.data == nil");
    session.reload();
    session.run("assert(wm.data.windows[1] ~= nil and wm.data.windows[2] == nil); assert(wm.data.windows[1].data.partner == nil)");
}

#[test]
fn an_object_used_as_a_key_stops_the_reload_and_says_why() {
    let mut session = Session::start("keys");
    let _window = session.client_with_window();
    session.run(r"marker = true; wm.data.by_window = { [wm.windows:get(1)] = true }");
    session.reload();
    let report = session.server.hazel.compositor.lua_errors.borrow().report(Instant::now()).unwrap_err();
    assert!(report.contains("wm.data.by_window has a window as a key; keep it as a value, or use window.data"), "{report}");
    assert!(session.evaluate("return marker").unwrap());
}
