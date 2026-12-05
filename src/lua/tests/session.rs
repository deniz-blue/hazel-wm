use std::{
    fs,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1};

use crate::compositor::headless_session::{HeadlessHazel, Recorded, TestConnection};

const PATIENCE: Duration = Duration::from_secs(5);

pub struct Session {
    pub server: HeadlessHazel,
    pub dir: PathBuf,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl Session {
    pub fn start(name: &str) -> Self {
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

    pub fn reload(&mut self) {
        let dir = self.dir.clone();
        self.server.execute(|hazel| hazel.load_lua_from(Ok(dir)));
        self.server.turn();
    }

    pub fn write_config_file(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.dir.join(name);
        fs::write(&path, contents).expect("config file");
        path
    }

    pub fn client_with_window(&mut self) -> TestConnection {
        let mut client = self.server.connect();
        client.map_window(&mut self.server, (200, 150));
        client
    }

    pub fn client_with_layer(&mut self) -> TestConnection {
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

    pub fn evaluate(&mut self, code: &str) -> mlua::Result<bool> {
        let lua = self.server.hazel.lua.lua.clone();
        self.server.execute(|_| lua.load(code).eval::<Option<bool>>()).map(Option::unwrap_or_default)
    }

    pub fn run(&mut self, code: &str) {
        if let Err(error) = self.evaluate(code) {
            panic!("{code}\n{error}");
        }
        self.assert_no_lua_errors();
    }

    pub fn turn_until(&mut self, condition: &str) {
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

pub const HANDLES: &str = r#"
function window() return wm.windows[1] end
function layer() return wm.layers[1] end
function output() return wm.outputs:name("virt-1") end
function seat() return wm.input.seats:default() end
function device() return wm.input.devices[1] end
"#;
