use std::{
    fs,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1};

use crate::core::headless_session::{HeadlessHazel, Recorded, TestConnection};

const PATIENCE: Duration = Duration::from_secs(5);

pub(super) struct Session {
    pub(super) server: HeadlessHazel,
    dir: PathBuf,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl Session {
    pub(super) fn start(name: &str) -> Self {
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

    pub(super) fn reload(&mut self) {
        let dir = self.dir.clone();
        self.server.execute(|hazel| hazel.load_lua_from(Ok(dir)));
        self.server.turn();
    }

    pub(super) fn write_config_file(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.dir.join(name);
        fs::write(&path, contents).expect("config file");
        path
    }

    pub(super) fn client_with_window(&mut self) -> TestConnection {
        let mut client = self.server.connect();
        client.map_window(&mut self.server, (200, 150));
        client
    }

    pub(super) fn client_with_layer(&mut self) -> TestConnection {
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

    pub(super) fn evaluate(&mut self, code: &str) -> mlua::Result<bool> {
        let lua = self.server.hazel.lua.lua.clone();
        self.server.execute(|_| lua.load(code).eval::<Option<bool>>()).map(Option::unwrap_or_default)
    }

    pub(super) fn run(&mut self, code: &str) {
        if let Err(error) = self.evaluate(code) {
            panic!("{code}\n{error}");
        }
        self.assert_no_lua_errors();
    }

    pub(super) fn turn_until(&mut self, condition: &str) {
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

pub(super) const HANDLES: &str = r#"
function window() return wm.windows[1] end
function layer() return wm.layers[1] end
function output() return wm.outputs:name("virt-1") end
function seat() return wm.input.seats:default() end
function device() return wm.input.devices[1] end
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
fn a_removed_handler_can_still_read_its_unplugged_device() {
    let mut session = Session::start("device-removed");
    session.run(HANDLES);
    session.run(
        r#"
        held = device()
        held.data.mark = "mine"
        held:on("removed", function(gone)
            wm.data.heard = {
                mark = gone.data.mark,
                name = gone.name,
                listed = #wm.input.devices,
                same = gone == held,
                changed = pcall(gone.set_seat, gone, "other"),
            }
        end)
        held:on("removed", function() wm.data.unlistened = true end)()
        "#,
    );
    session.server.unplug_keyboard_and_pointer();
    session.run(
        r#"
        local heard = wm.data.heard
        assert(heard.mark == "mine" and heard.name == "headless keyboard and pointer")
        assert(heard.listed == 0 and heard.same and not heard.changed)
        assert(wm.data.unlistened == nil)
        assert(held.data == nil)
        assert(not pcall(function() return held.name end))
        assert(not pcall(held.on, held, "removed", function() end))
        wm.data.heard = nil
        "#,
    );
    session.server.plug_in_keyboard_and_pointer();
    session.server.unplug_keyboard_and_pointer();
    session.run("assert(wm.data.heard == nil)");
}

#[test]
fn a_removed_handler_added_in_new_device_is_heard_once_after_reloads() {
    let mut session = Session::start("device-removed-reload");
    fs::write(
        session.dir.join("main.lua"),
        r#"wm.input:on("new_device", function(device)
            device:on("removed", function() wm.data.removals = (wm.data.removals or 0) + 1 end)
        end)"#,
    )
    .expect("main.lua");
    session.reload();
    session.reload();
    session.server.unplug_keyboard_and_pointer();
    session.run("assert(wm.data.removals == 1)");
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
        local first, second = wm.windows[1], wm.windows[2]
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
fn an_object_used_as_a_key_is_left_out_and_the_reload_goes_on() {
    let mut session = Session::start("keys");
    let _window = session.client_with_window();
    session.run(r"marker = true; wm.data.by_window = { [wm.windows[1]] = true, kept = true }");
    session.reload();
    let report = session.server.hazel.compositor.lua_errors.borrow().report(Instant::now()).unwrap_err();
    assert!(report.contains("wm.data.by_window has a window as a key; keep it as a value, or use window.data"), "{report}");
    assert!(session.evaluate("return marker == nil and wm.data.by_window.kept and next(wm.data.by_window, 'kept') == nil").unwrap());
}

#[test]
fn a_function_in_data_is_left_out_so_a_fixed_config_still_loads() {
    let mut session = Session::start("function-in-data");
    session.run("marker = true; wm.data.hook = print; wm.data.count = 3");
    session.reload();
    let report = session.server.hazel.compositor.lua_errors.borrow().report(Instant::now()).unwrap_err();
    assert!(report.contains("Left out of the reload:\nwm.data.hook is a function"), "{report}");
    assert!(session.evaluate("return marker == nil and wm.data.hook == nil and wm.data.count == 3").unwrap());
}

#[test]
fn drawables_kept_in_data_stay_in_their_lists_through_a_reload_and_the_others_go() {
    let mut session = Session::start("drawables");
    let _window = session.client_with_window();
    session.run(HANDLES);
    session.run(
        r#"
        local below = DrawableRect({ width = 10, height = 10 })
        local title = DrawableText({ text = "kept" })
        local forgotten = DrawableRect({ width = 5, height = 5 })
        local panel = DrawableRect({ width = 20, height = 20 })
        window().drawables = { below, forgotten, title }
        output().drawables:add(panel)
        wm.drawables:add(panel)
        seat().pointer.cursor.drawables:add(title)
        window().data.parts = { below = below, title = title }
        wm.data.panel = panel
        wm.data.again = panel
        "#,
    );
    session.reload();
    session.run(HANDLES);
    session.run(
        r#"
        local parts, panel = window().data.parts, wm.data.panel
        assert(panel == wm.data.again and parts.title.text == "kept")
        local listed = window().drawables:to_list()
        assert(#listed == 2 and listed[1] == parts.below and listed[2] == parts.title)
        assert(#output().drawables:to_list() == 1 and output().drawables[1] == panel)
        assert(#wm.drawables:to_list() == 1 and wm.drawables[1] == panel)
        assert(seat().pointer.cursor.drawables[1] == parts.title)
        window().data.parts, wm.data.panel, wm.data.again = nil, nil, nil
        "#,
    );
    session.reload();
    session.run(HANDLES);
    session.run("assert(#window().drawables:to_list() == 0 and #output().drawables:to_list() == 0 and #wm.drawables:to_list() == 0)");
}

#[test]
fn a_config_that_fails_to_load_leaves_carried_drawables_as_they_were() {
    let mut session = Session::start("failed-drawables");
    session.run(r"wm.data.panel = DrawableRect({ width = 20, height = 20 }); wm.drawables:add(wm.data.panel); wm.drawables:add(DrawableRect())");
    let broken = "wm.data.panel.width = 99\nwm.drawables:clear()\nerror('broken')";
    fs::write(session.dir.join("main.lua"), broken).expect("main.lua");
    session.reload();
    session.server.hazel.compositor.lua_errors.borrow().report(Instant::now()).unwrap_err();
    assert!(session.evaluate("return #wm.drawables:to_list() == 2 and wm.drawables[1] == wm.data.panel and wm.data.panel.width.target == 20").unwrap());
}

#[test]
fn a_carried_drawable_outlives_its_window_without_a_list_and_a_picture_of_a_gone_window_reads_nil() {
    let mut session = Session::start("gone-parent");
    let window = session.client_with_window();
    session.run(HANDLES);
    session.run(
        r"
        held = window()
        wm.data.badge = DrawableRect({ width = 8, height = 8 })
        wm.data.picture = DrawableWindow({ window = held, width = 40, height = 30 })
        held.drawables:add(wm.data.badge)
        wm.drawables:add(wm.data.picture)
        ",
    );
    drop(window);
    session.turn_until("held.data == nil");
    session.run("held.drawables:add(wm.data.badge)");
    session.reload();
    session.run(
        r"
        assert(#wm.drawables:to_list() == 1 and wm.drawables[1] == wm.data.picture)
        assert(wm.data.picture.window == nil)
        assert(not wm.data.badge:contains(Point(0, 0)))
        wm.drawables:add(wm.data.badge)
        ",
    );
    assert_eq!(session.server.hazel.compositor.drawing.parents().count(), 1);
}

#[test]
fn a_carried_image_keeps_its_picture_when_the_file_is_gone() {
    let mut session = Session::start("image");
    let file = session.dir.join("dot.png");
    let mut encoder = png::Encoder::new(fs::File::create(&file).expect("png"), 2, 2);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header().expect("header").write_image_data(&[255; 16]).expect("pixels");
    session.run(&format!(r#"wm.data.dot = DrawableImage({{ path = "{}" }}); wm.drawables:add(wm.data.dot)"#, file.display()));
    fs::remove_file(&file).expect("remove");
    session.reload();
    session.run(r#"assert(wm.drawables[1] == wm.data.dot and wm.data.dot.kind == "image")"#);
}

#[test]
fn a_drawable_used_as_a_key_is_left_out_and_says_why() {
    let mut session = Session::start("drawable-keys");
    session.run("wm.data.by_drawable = { [DrawableRect()] = true }");
    session.reload();
    let report = session.server.hazel.compositor.lua_errors.borrow().report(Instant::now()).unwrap_err();
    assert!(report.contains("wm.data.by_drawable has a drawable as a key; keep it as a value"), "{report}");
}

#[test]
fn a_carried_drawable_stays_on_a_window_that_is_still_animating_closed() {
    let mut session = Session::start("closing-drawables");
    let window = session.client_with_window();
    session.run(HANDLES);
    session.run(
        r#"
        held = window()
        wm.data.badge = DrawableRect({ width = 8, height = 8 })
        held.drawables:add(wm.data.badge)
        held:on("closed", function(closing) closing.box.opacity = Animated.tween(0, 60000) end)
        "#,
    );
    drop(window);
    session.turn_until("held.data == nil");
    session.reload();
    assert_eq!(session.server.hazel.compositor.closing_windows.windows.len(), 1);
    assert_eq!(session.server.hazel.compositor.drawing.parents().count(), 1);
}

#[test]
fn a_list_kept_in_data_is_still_a_list_after_a_reload() {
    let mut session = Session::start("lists");
    let _window = session.client_with_window();
    session.run(HANDLES);
    session.run(
        r#"
        wm.data.order = List({ window() })
        window().data.badges = List({ DrawableRect({ width = 8, height = 8 }) })
        window().drawables = window().data.badges
        wm.drawables = List({ DrawableRect({ width = 20, height = 20 }), DrawableText({ text = "kept" }) })
        wm.data.texts = wm.drawables:filter(function(drawable) return drawable.kind == "text" end)
        "#,
    );
    session.run("assert(#wm.drawables == 2 and #window().drawables == 1)");
    session.reload();
    session.run(HANDLES);
    session.run(
        r"
        assert(wm.data.order:find(function(held) return held == window() end) == window())
        local function any() return true end
        assert(#window().drawables == 1 and window().drawables[1] == window().data.badges:find(any))
        assert(#wm.drawables == 1 and wm.drawables[1] == wm.data.texts:find(any))
        ",
    );
}
