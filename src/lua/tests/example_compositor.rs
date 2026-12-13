use std::{fs, time::Instant};

use crate::compositor::headless_session::{HeadlessHazel, TestConnection};

const ANIMATIONS_OVER_MS: f64 = 10_000.0;
const TURNS_FOR_THE_MAP_CAMERA: usize = 40;

const HELPERS: &str = r#"
desktop = require("desktop")
seat = wm.input.seats:default()
function tap(...)
    local names = { ... }
    for index = 1, #names do seat.keyboard:press(Key[names[index]]) end
    for index = #names, 1, -1 do seat.keyboard:release(Key[names[index]]) end
end
function drag(from, to)
    seat.pointer.position = from
    seat.pointer:press(Button.Left)
    seat.pointer.position = to
    seat.pointer:release(Button.Left)
end
function click(point) drag(point, point) end
function focused() return desktop.arrange.focused_window() end
function entry() return desktop.arrange.entry(focused()) end
function content() return desktop.arrange.target_rect(focused()) end
function titlebar() return Point(content().x + 40, content().y - 13) end
function output() return wm.outputs:name("virt-1") end
"#;

struct Example {
    server: HeadlessHazel,
    client: TestConnection,
}

impl Example {
    fn with_windows(name: &str, count: usize) -> Self {
        let mut server = start_example(name);
        let mut client = server.connect();
        for _ in 0..count {
            client.map_window(&mut server, (400, 300));
        }
        let mut example = Self { server, client };
        example.run(HELPERS);
        example
    }

    fn run(&mut self, code: &str) {
        let lua = self.server.hazel.lua.lua.clone();
        if let Err(error) = self.server.execute(|_| lua.load(code).exec()) {
            panic!("{code}\n{error}");
        }
        self.client.roundtrip(&mut self.server).expect("client");
        assert_no_lua_errors(&self.server);
    }

    fn settle(&mut self) {
        self.server.execute(|hazel| hazel.compositor.frame_clock.advance_to(hazel.compositor.frame_clock.now_ms() + ANIMATIONS_OVER_MS));
        for _ in 0..TURNS_FOR_THE_MAP_CAMERA {
            self.server.turn();
        }
        assert_no_lua_errors(&self.server);
    }
}

fn start_example(name: &str) -> HeadlessHazel {
    let mut server = HeadlessHazel::start();
    server.plug_in_keyboard_and_pointer();
    server.add_output("virt-1", 1280, 720);
    load_example(&mut server, name);
    server
}

fn load_example(server: &mut HeadlessHazel, name: &str) {
    let dir = std::env::temp_dir().join(format!("hazel-example-test-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir).expect("config dir");
    let main = format!(
        r#"
        package.path = "{}/test/?.lua;" .. package.path
        wm.input:on("new_device", function(device) device.keyboard_layout = "us" end)
        require("desktop").setup()
        "#,
        env!("CARGO_MANIFEST_DIR")
    );
    fs::write(dir.join("main.lua"), main).expect("main.lua");
    server.execute(|hazel| hazel.load_lua_from(Ok(dir.clone())));
    server.turn();
    fs::remove_dir_all(dir).expect("remove config dir");
    assert_no_lua_errors(server);
}

fn assert_no_lua_errors(server: &HeadlessHazel) {
    if let Err(report) = server.hazel.compositor.lua_errors.borrow().report(Instant::now()) {
        panic!("{report}");
    }
}

#[test]
fn the_example_compositor_loads() {
    start_example("load");
}

#[test]
fn the_example_key_bindings_do_what_they_say() {
    let mut example = Example::with_windows("keys", 3);
    example.run(r#"tap("Super_L", "space"); assert(desktop.arrange.mode_of(output()) == "master", "mode")"#);
    example.run(r#"local before = focused(); tap("Super_L", "h"); assert(focused() ~= before, "focus left")"#);
    example.run(r#"tap("Super_L", "Control_L", "l"); tap("Super_L", "minus"); tap("Super_L", "equal")"#);
    example.run(r#"local before = content(); tap("Super_L", "Shift_L", "l"); assert(content().x ~= before.x or content().y ~= before.y, "swap")"#);
    example.run(r#"tap("Super_L", "space"); assert(desktop.arrange.mode_of(output()) == "floating", "floating")"#);
    example.run(r#"tap("Super_L", "f"); assert(entry().snap == "maximized", "maximize")"#);
    example.run(r#"tap("Super_L", "f"); assert(entry().snap == nil, "unmaximize")"#);
    example.run(r#"tap("Super_L", "Shift_L", "f"); assert(entry().fullscreen, "fullscreen")"#);
    example.run(r#"tap("Super_L", "Shift_L", "f"); assert(not entry().fullscreen, "unfullscreen")"#);
    example.run(r#"tap("Super_L", "n"); assert(#desktop.arrange.minimized_windows() == 1, "minimize")"#);
    example.run(r#"tap("Super_L", "Shift_L", "n"); assert(#desktop.arrange.minimized_windows() == 0, "restore")"#);
    example.run(r#"tap("Super_L", "o"); assert(desktop.map.is_open(), "map")"#);
    example.settle();
    example.run(r#"for _, name in ipairs({ "equal", "minus", "0", "Left", "Right", "Up", "Down" }) do tap(name) end"#);
    example.run(r#"tap("Escape"); assert(not desktop.map.is_open(), "map closed")"#);
    example.run(r#"tap("Super_L", "q")"#);
    assert!(example.client.has_received("xdg_toplevel.Close"));
}

#[test]
fn the_example_windows_follow_the_mouse() {
    let mut example = Example::with_windows("mouse", 2);
    example.run(r#"desktop.arrange.set_mode(output(), "floating")"#);
    example.settle();
    example.run(r"local x = content().x; drag(titlebar(), titlebar() + Point(100, 50)); assert(content().x == x + 100, content().x)");
    example.settle();
    example.run(r"click(titlebar()); click(titlebar()); assert(entry().snap == 'maximized', 'double click')");
    example.settle();
    example.run(r"click(Point(content().x + content().width - 39, content().y - 13)); assert(entry().snap == nil, 'maximize button')");
    example.settle();
    example.run(
        r"
        local width = content().width
        local edge = Point(content().x + content().width + 3, content().y + content().height // 2)
        drag(edge, edge + Point(80, 0))
        assert(entry().floating.width == width + 80, entry().floating.width)
    ",
    );
    example.settle();
    example.run(r"drag(titlebar(), Point(0, 300)); assert(entry().snap == 'left', tostring(entry().snap))");
    example.settle();
    example.run(r"click(Point(content().x + content().width - 61, content().y - 13)); assert(#desktop.arrange.minimized_windows() == 1, 'minimize button')");
    example.settle();
    example.run(r"click(Point(content().x + content().width - 17, content().y - 13))");
    assert!(example.client.has_received("xdg_toplevel.Close"));
}

#[test]
fn the_example_map_moves_windows_between_outputs() {
    let mut example = Example::with_windows("map", 2);
    example.server.add_output("virt-2", 800, 600);
    example.server.turn();
    example.run(r#"tap("Super_L", "o")"#);
    example.settle();
    example.run(
        r"
        function on_map(point)
            local camera = desktop.map.camera()
            return point * camera.scale + Point(camera.x, camera.y)
        end
        moved = focused()
        local target = wm.outputs:name('virt-2').area.target
        drag(on_map(desktop.arrange.drawn_rect(moved):center()), on_map(target:center()))
        assert(desktop.arrange.output_of(moved).name == 'virt-2', desktop.arrange.output_of(moved).name)
    ",
    );
    example.settle();
    example.run(r"drag(Point(5, 5), Point(60, 40)); seat.pointer:scroll(0, 15, 'wheel'); seat.pointer:scroll(0, -15, 'wheel')");
    example.run(r"seat.pointer:gesture('pinch', 'begin'); seat.pointer:gesture('pinch', 'update', { scale = 1.4 }); seat.pointer:gesture('pinch', 'end')");
    example.server.add_output("virt-3", 800, 600);
    example.server.turn();
    example.settle();
    example.run(r"wm.outputs:name('virt-2'):remove()");
    example.settle();
    example.run(r"assert(desktop.arrange.output_of(moved).name ~= 'virt-2', 'moved off'); tap('Escape')");
}

#[test]
fn the_example_keeps_its_windows_through_a_reload_and_a_replugged_output() {
    let mut example = Example::with_windows("reload", 3);
    let mut other = example.server.connect();
    other.map_window(&mut example.server, (400, 300));
    example.run(r#"tap("Super_L", "space"); tap("Super_L", "space"); tap("Super_L", "n")"#);
    example.run(
        r"
        wm.data.expected = { mode = desktop.arrange.mode_of(output()), order = {}, minimized = desktop.arrange.minimized_windows()[1] }
        for index, window in ipairs(desktop.arrange.output_state(output()).order) do wm.data.expected.order[index] = window end
    ",
    );
    load_example(&mut example.server, "reload");
    example.run(HELPERS);
    example.run(
        r"
        local expected = wm.data.expected
        assert(desktop.arrange.mode_of(output()) == expected.mode, 'mode')
        assert(desktop.arrange.minimized_windows()[1] == expected.minimized, 'minimized')
        local order = desktop.arrange.output_state(output()).order
        assert(#order == 4 and #expected.order == 4, #order)
        for index, window in ipairs(order) do assert(window == expected.order[index], 'order') end
    ",
    );
    example.server.disconnect(other);
    example.settle();
    example.run(r"assert(#desktop.arrange.windows() == 3 and #desktop.arrange.output_state(output()).order == 3, 'closed')");
    example.run(r"output():remove()");
    example.server.add_output("virt-2", 800, 600);
    example.server.turn();
    example.settle();
    example.run(
        r"
        local virt = wm.outputs:name('virt-2')
        for _, window in ipairs(desktop.arrange.windows()) do assert(desktop.arrange.output_of(window) == virt, 'adopted') end
        assert(#desktop.arrange.output_state(virt).order == 3, 'ordered')
    ",
    );
}

#[test]
fn the_example_decorations_are_carried_through_a_reload() {
    let mut example = Example::with_windows("carry", 2);
    let decorated = r#"
        for _, window in ipairs(wm.windows:to_list()) do
            local made = require("windower").decoration(window)
            assert(#window.drawables:to_list() == 5 and window.drawables[1] == made.frame, #window.drawables:to_list())
        end
    "#;
    example.run(decorated);
    example.run(r#"wm.data.frame = require("windower").decoration(focused()).frame"#);
    load_example(&mut example.server, "carry");
    example.run(HELPERS);
    example.run(decorated);
    example.run(r#"assert(require("windower").decoration(focused()).frame == wm.data.frame)"#);
}
