use std::{collections::HashMap, ffi::OsString, sync::Arc};

use smithay::{
    backend::{allocator::dmabuf::Dmabuf, input::InputTime},
    desktop::{Space, Window},
    input::{Seat, pointer::PointerHandle, touch::TouchHandle},
    output::Output,
    reexports::{
        calloop::LoopHandle,
        wayland_server::{DisplayHandle, protocol::wl_surface::WlSurface},
    },
    utils::{Clock, Logical, Monotonic, Point},
    wayland::{dmabuf::ImportNotifier, foreign_toplevel_list::ForeignToplevelHandle, socket::ListeningSocketSource},
};
use tracing::{error, info};

use crate::{
    animation::FrameClock,
    capture::screenshot::ScreenshotRequest,
    clipboard::ClipboardState,
    compositor::{Hazel, HazelEventLoop, protocol_states::ProtocolStates},
    drawing::{Drawing, pixels::Color},
    input::{devices::InputDevice, virtual_devices::VirtualDevices},
    keyboard::{lock_keys::LockKeyState, settings::KeyboardSettings},
    lua::errors::{LuaErrorBoxes, SharedLuaErrors},
    pointer::{cursor::images::CursorImages, state::PointerState},
    render::{backdrop::Backdrop, blur::Blur},
    session::lock::SessionLock,
    surface::client_state::ClientState,
    touch::TouchState,
    window::closing::ClosingWindows,
};

const DEFAULT_BACKDROP_COLOR: Color = [26.0 / 255.0, 26.0 / 255.0, 26.0 / 255.0, 1.0];

pub struct HazelCompositor {
    pub loop_handle: LoopHandle<'static, Hazel>,
    pub socket_name: OsString,
    pub space: Space<Window>,
    pub protocols: ProtocolStates,
    pub seats: HashMap<String, Seat<Hazel>>,
    pub input_devices: Vec<InputDevice>,
    pub just_removed_input_device: Option<InputDevice>,
    pub virtual_devices: VirtualDevices,
    pub seat_keyboard_settings: HashMap<String, KeyboardSettings>,
    pub lock_keys_of_removed_seat_keyboards: HashMap<String, LockKeyState>,
    pub pointers: HashMap<PointerHandle<Hazel>, PointerState>,
    pub touches: HashMap<TouchHandle<Hazel>, TouchState>,
    pub screenshot_requests: Vec<ScreenshotRequest>,
    pub clipboard: ClipboardState,
    pub session_lock: SessionLock,
    pub backdrop: Backdrop,
    pub blur: Blur,
    pub listed_toplevels: Vec<(Window, ForeignToplevelHandle)>,
    pub pending_dmabuf_imports: Vec<(Dmabuf, ImportNotifier)>,
    pub hidden_windows: Vec<(Window, Point<i32, Logical>)>,
    pub pending_focus_changes: Vec<(Seat<Hazel>, Option<Window>)>,
    pub removed_seats: Vec<Seat<Hazel>>,
    pub cursor_images: CursorImages,
    pub window_focused_by_seat: HashMap<String, Window>,
    pub idle_inhibitors: Vec<WlSurface>,
    pub presentation_clock: Clock<Monotonic>,
    pub presentation_sequence: u64,
    pub drawing: Drawing,
    pub frame_clock: FrameClock,
    pub closing_windows: ClosingWindows,
    pub lua_errors: SharedLuaErrors,
    pub all_outputs: Vec<Output>,
    pub lua_error_boxes: LuaErrorBoxes,
}

impl HazelCompositor {
    pub fn new(event_loop: &HazelEventLoop, dh: &DisplayHandle) -> Self {
        let space = Space::default();

        let mut compositor = Self {
            loop_handle: event_loop.handle(),
            space,
            socket_name: OsString::new(),
            protocols: ProtocolStates::new(dh, event_loop),
            seats: HashMap::new(),
            input_devices: vec![],
            just_removed_input_device: None,
            virtual_devices: VirtualDevices::default(),
            seat_keyboard_settings: HashMap::new(),
            lock_keys_of_removed_seat_keyboards: HashMap::new(),
            pointers: HashMap::new(),
            touches: HashMap::new(),
            screenshot_requests: vec![],
            clipboard: ClipboardState::default(),
            session_lock: SessionLock::default(),
            backdrop: Backdrop::new(DEFAULT_BACKDROP_COLOR),
            blur: Blur::default(),
            listed_toplevels: vec![],
            pending_dmabuf_imports: vec![],
            hidden_windows: vec![],
            pending_focus_changes: vec![],
            removed_seats: vec![],
            cursor_images: CursorImages::default(),
            window_focused_by_seat: HashMap::new(),
            idle_inhibitors: vec![],
            presentation_clock: Clock::new(),
            presentation_sequence: 0,
            drawing: Drawing::default(),
            frame_clock: FrameClock::default(),
            closing_windows: ClosingWindows::default(),
            lua_errors: SharedLuaErrors::default(),
            all_outputs: vec![],
            lua_error_boxes: LuaErrorBoxes::default(),
        };
        compositor.create_default_seat(dh);
        compositor
    }

    pub fn input_time_now(&self) -> InputTime {
        InputTime::from_micros(self.presentation_clock.now().as_micros())
    }

    pub fn listen_for_clients(&mut self, event_loop: &HazelEventLoop) -> Result<(), Box<dyn std::error::Error>> {
        let listening_socket = ListeningSocketSource::new_auto()?;
        let socket_name = listening_socket.socket_name().to_os_string();
        let loop_handle = event_loop.handle();

        loop_handle
            .insert_source(listening_socket, move |client_stream, (), state| {
                info!("New client connection");
                let client = state.display_handle.insert_client(client_stream, Arc::new(ClientState::default()));
                if let Err(error) = client {
                    error!("Could not accept a client connection: {error}");
                }
            })
            .map_err(|error| error.to_string())?;

        self.socket_name = socket_name;
        Ok(())
    }
}
