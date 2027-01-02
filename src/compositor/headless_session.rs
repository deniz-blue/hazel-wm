use std::{
    fmt::Debug,
    os::{fd::AsFd, unix::net::UnixStream},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use rustix::fs::{MemfdFlags, ftruncate, memfd_create};
use smithay::{
    backend::input::{Device, DeviceCapability},
    reexports::{
        calloop::EventLoop,
        wayland_server::{Display, backend::ClientId},
    },
};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
    protocol::{
        wl_buffer::WlBuffer,
        wl_callback,
        wl_compositor::WlCompositor,
        wl_registry,
        wl_shm::{Format, WlShm},
        wl_surface::WlSurface,
    },
};
use wayland_protocols::xdg::shell::client::{
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::XdgToplevel,
    xdg_wm_base::XdgWmBase,
};

use crate::{
    backend::{Backend, HeadlessGamma},
    compositor::{GlobalHazel, Hazel, HazelEventLoop, state::HazelCompositor, termination_signals::quit_on_termination_signals},
    input::devices::LibinputHandle,
    output::gamma::ramp::GammaRamp,
    surface::client_state::ClientState,
};

const ROUNDTRIP_TURNS: usize = 500;
const LONGEST_WAIT_FOR_A_HANGUP: Duration = Duration::from_secs(5);

pub struct HeadlessHazel {
    event_loop: HazelEventLoop,
    pub hazel: Hazel,
}

impl HeadlessHazel {
    pub fn start() -> Self {
        let mut event_loop: HazelEventLoop = EventLoop::try_new().expect("event loop");
        let display: Display<Hazel> = Display::new().expect("display");
        let compositor = HazelCompositor::new(&event_loop, &display.handle());
        let backend = Backend::Headless { requested_vt_switches: Vec::new(), gamma: HeadlessGamma::default(), probe_results_to_wait_for: 0 };
        let mut hazel = Hazel::assemble(&mut event_loop, display, compositor, backend).expect("hazel");
        GlobalHazel::execute(&mut hazel, |hazel| hazel.lua.init_globals()).expect("lua globals");
        Self { event_loop, hazel }
    }

    pub fn turn(&mut self) {
        GlobalHazel::execute(&mut self.hazel, |hazel| {
            self.event_loop.dispatch(Some(Duration::ZERO), hazel).expect("dispatch");
            hazel.finish_event_loop_turn();
        });
        self.hazel.display_handle.flush_clients().expect("flush");
    }

    pub fn dispatch_events_for(&mut self, duration: Duration) {
        let end = Instant::now() + duration;
        GlobalHazel::execute(&mut self.hazel, |hazel| {
            while let Some(left) = end.checked_duration_since(Instant::now()) {
                self.event_loop.dispatch(Some(left), hazel).expect("dispatch");
            }
        });
    }

    pub fn quit_on_termination_signals(&mut self) {
        quit_on_termination_signals(&self.event_loop.handle()).expect("signal handlers");
    }

    pub fn run_until_quit(&mut self, longest: Duration) -> bool {
        let end = Instant::now() + longest;
        let loop_signal = self.event_loop.get_signal();
        GlobalHazel::execute(&mut self.hazel, |hazel| {
            let give_up_when_late = |_: &mut Hazel| {
                if Instant::now() > end {
                    loop_signal.stop();
                }
            };
            self.event_loop.run(Some(Duration::from_millis(10)), hazel, give_up_when_late).expect("run");
        });
        Instant::now() <= end
    }

    pub fn execute<R>(&mut self, f: impl FnOnce(&mut Hazel) -> R) -> R {
        GlobalHazel::execute(&mut self.hazel, f)
    }

    pub fn add_output(&mut self, name: &str, width: i32, height: i32) -> smithay::output::Output {
        self.execute(|hazel| hazel.add_virtual_output(name, (width, height).into())).expect("output")
    }

    pub fn requested_vt_switches(&self) -> &[u32] {
        let Backend::Headless { requested_vt_switches, .. } = &self.hazel.backend else { unreachable!("a headless session has a headless backend") };
        requested_vt_switches
    }

    pub fn give_outputs_gamma(&mut self, size: u32) {
        let Backend::Headless { gamma, .. } = &mut self.hazel.backend else { unreachable!("a headless session has a headless backend") };
        gamma.size = size;
    }

    pub fn pretend_probe_results_are_awaited(&mut self, results: u32) {
        let Backend::Headless { probe_results_to_wait_for, .. } = &mut self.hazel.backend else { unreachable!("a headless session has a headless backend") };
        *probe_results_to_wait_for = results;
    }

    pub fn finish_pretended_probe(&mut self) {
        let Backend::Headless { probe_results_to_wait_for, .. } = &mut self.hazel.backend else { unreachable!("a headless session has a headless backend") };
        *probe_results_to_wait_for -= 1;
        self.execute(|hazel| hazel.recheck_overdue_outputs(1, |_| true));
    }

    pub fn applied_gamma(&self, output: &str) -> Option<GammaRamp> {
        let Backend::Headless { gamma, .. } = &self.hazel.backend else { unreachable!("a headless session has a headless backend") };
        gamma.applied.get(output).cloned()
    }

    pub fn plug_in_keyboard_and_pointer(&mut self) {
        self.execute(|hazel| hazel.on_device_added(&KeyboardAndPointer)).expect("input device");
    }

    pub fn unplug_keyboard_and_pointer(&mut self) {
        self.execute(|hazel| hazel.on_device_removed(&KeyboardAndPointer)).expect("input device");
    }

    pub fn connect(&mut self) -> TestConnection {
        let (client_end, server_end) = UnixStream::pair().expect("socket pair");
        let id_on_server = self.hazel.display_handle.insert_client(server_end, Arc::new(ClientState::default())).expect("client").id();
        let connection = Connection::from_socket(client_end).expect("connection");
        let queue = connection.new_event_queue();
        let registry = connection.display().get_registry(&queue.handle(), ());
        let mut connected = TestConnection { connection, queue, registry, id_on_server, client: TestClient::default() };
        connected.roundtrip(self).expect("globals");
        connected
    }

    pub fn disconnect(&mut self, connection: TestConnection) {
        let id = connection.id_on_server.clone();
        drop(connection);
        let end = Instant::now() + LONGEST_WAIT_FOR_A_HANGUP;
        // A child another thread has forked holds a copy of the socket until it execs, so the hangup can arrive late.
        while self.hazel.display_handle.backend_handle().get_client_data(id.clone()).is_ok() {
            assert!(Instant::now() < end, "the compositor never saw the client disconnect");
            thread::sleep(Duration::from_millis(1));
            self.turn();
        }
        self.turn();
    }
}

#[derive(Debug, PartialEq, Eq, Hash)]
struct KeyboardAndPointer;

impl Device for KeyboardAndPointer {
    fn id(&self) -> String {
        "headless".to_owned()
    }

    fn name(&self) -> String {
        "headless keyboard and pointer".to_owned()
    }

    fn has_capability(&self, capability: DeviceCapability) -> bool {
        matches!(capability, DeviceCapability::Keyboard | DeviceCapability::Pointer)
    }

    fn usb_id(&self) -> Option<(u32, u32)> {
        None
    }

    fn syspath(&self) -> Option<PathBuf> {
        None
    }
}

impl LibinputHandle for KeyboardAndPointer {
    fn libinput_device(&self) -> Option<smithay::reexports::input::Device> {
        None
    }
}

#[derive(Default)]
pub struct TestClient {
    globals: Vec<(u32, String, u32)>,
    pub received: Vec<String>,
}

pub struct Recorded;

pub struct TestConnection {
    connection: Connection,
    queue: EventQueue<TestClient>,
    registry: wl_registry::WlRegistry,
    id_on_server: ClientId,
    pub client: TestClient,
}

impl TestConnection {
    pub fn handle(&self) -> QueueHandle<TestClient> {
        self.queue.handle()
    }

    pub fn bind<I>(&mut self) -> I
    where
        I: Proxy + 'static,
        TestClient: Dispatch<I, Recorded>,
    {
        self.bind_nth(0)
    }

    pub fn bind_nth<I>(&mut self, index: usize) -> I
    where
        I: Proxy + 'static,
        TestClient: Dispatch<I, Recorded>,
    {
        self.bind_global(index, Recorded)
    }

    pub fn bind_as<I, D>(&mut self, data: D) -> I
    where
        I: Proxy + 'static,
        D: Send + Sync + 'static,
        TestClient: Dispatch<I, D>,
    {
        self.bind_global(0, data)
    }

    fn bind_global<I, D>(&mut self, index: usize, data: D) -> I
    where
        I: Proxy + 'static,
        D: Send + Sync + 'static,
        TestClient: Dispatch<I, D>,
    {
        let wanted = I::interface();
        let mut advertised = self.client.globals.iter().filter(|(_, interface, _)| interface == wanted.name);
        let (name, _, version) = advertised.nth(index).expect("the global is advertised");
        self.registry.bind(*name, (*version).min(wanted.version), &self.queue.handle(), data)
    }

    pub fn shm_buffer(&mut self, size: (i32, i32), stride: i32) -> WlBuffer {
        let length = stride * size.1;
        let memory = memfd_create("hazel-test-buffer", MemfdFlags::CLOEXEC).expect("memfd");
        ftruncate(&memory, u64::try_from(length).expect("length")).expect("ftruncate");
        let shm: WlShm = self.bind();
        let pool = shm.create_pool(memory.as_fd(), length, &self.queue.handle(), Recorded);
        pool.create_buffer(0, size.0, size.1, stride, Format::Argb8888, &self.queue.handle(), Recorded)
    }

    pub fn map_window(&mut self, server: &mut HeadlessHazel, size: (i32, i32)) -> WlSurface {
        self.map_toplevel(server, size).0
    }

    pub fn attach_and_commit(&mut self, server: &mut HeadlessHazel, surface: &WlSurface, size: (i32, i32)) {
        let buffer = self.shm_buffer(size, size.0 * 4);
        surface.attach(Some(&buffer), 0, 0);
        surface.commit();
        self.roundtrip(server).expect("commit");
    }

    pub fn map_toplevel(&mut self, server: &mut HeadlessHazel, size: (i32, i32)) -> (WlSurface, XdgSurface, XdgToplevel) {
        let compositor: WlCompositor = self.bind();
        let shell: XdgWmBase = self.bind();
        let surface = compositor.create_surface(&self.queue.handle(), Recorded);
        let configured = Arc::new(AtomicU32::new(0));
        let shell_surface = shell.get_xdg_surface(&surface, &self.queue.handle(), configured.clone());
        let toplevel = shell_surface.get_toplevel(&self.queue.handle(), Recorded);
        surface.commit();
        self.roundtrip(server).expect("configure");
        shell_surface.ack_configure(configured.load(Ordering::SeqCst));
        self.attach_and_commit(server, &surface, size);
        (surface, shell_surface, toplevel)
    }

    pub fn latest_serial(&self, event: &str) -> u32 {
        let received = self.client.received.iter().rev().find(|received| received.starts_with(event)).expect("the event arrived");
        let digits = received.split_once("serial: ").expect("a serial").1;
        digits.chars().take_while(char::is_ascii_digit).collect::<String>().parse().expect("a number")
    }

    pub fn roundtrip(&mut self, server: &mut HeadlessHazel) -> Result<(), String> {
        let done = Arc::new(AtomicBool::new(false));
        self.connection.display().sync(&self.queue.handle(), done.clone());
        for _ in 0..ROUNDTRIP_TURNS {
            let _ = self.connection.flush();
            server.turn();
            if let Some(guard) = self.connection.prepare_read() {
                let _ = guard.read();
            }
            let dispatched = self.queue.dispatch_pending(&mut self.client);
            if let Some(error) = self.connection.protocol_error() {
                return Err(format!("protocol error {} on {}", error.code, error.object_interface));
            }
            dispatched.map_err(|error| error.to_string())?;
            if done.load(Ordering::SeqCst) {
                return Ok(());
            }
        }
        Err("the compositor did not answer".to_owned())
    }

    pub fn has_received(&self, fragment: &str) -> bool {
        self.client.received.iter().any(|event| event.contains(fragment))
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for TestClient {
    fn event(state: &mut Self, _: &wl_registry::WlRegistry, event: wl_registry::Event, (): &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, version } = event {
            state.globals.push((name, interface, version));
        }
    }
}

impl Dispatch<wl_callback::WlCallback, Arc<AtomicBool>> for TestClient {
    fn event(_: &mut Self, _: &wl_callback::WlCallback, _: wl_callback::Event, done: &Arc<AtomicBool>, _: &Connection, _: &QueueHandle<Self>) {
        done.store(true, Ordering::SeqCst);
    }
}

impl Dispatch<XdgSurface, Arc<AtomicU32>> for TestClient {
    fn event(state: &mut Self, _: &XdgSurface, event: xdg_surface::Event, configured: &Arc<AtomicU32>, _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_surface::Event::Configure { serial } = event {
            configured.store(serial, Ordering::SeqCst);
        }
        state.received.push(format!("xdg_surface.{event:?}"));
    }
}

impl<I> Dispatch<I, Recorded> for TestClient
where
    I: Proxy,
    I::Event: Debug,
{
    fn event(state: &mut Self, _: &I, event: I::Event, _: &Recorded, _: &Connection, _: &QueueHandle<Self>) {
        state.received.push(format!("{}.{event:?}", I::interface().name));
    }
}
