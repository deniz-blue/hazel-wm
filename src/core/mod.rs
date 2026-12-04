use std::{cell::Cell, error::Error as StdError, rc::Rc, time::Instant};

use smithay::reexports::{
    calloop::{EventLoop, Interest, LoopSignal, Mode, PostAction, generic::Generic},
    wayland_server::{Display, DisplayHandle},
};
use tracing::{debug, error};

use crate::{
    backend::{Backend, BackendKind},
    core::{
        commit_barriers::CommitBarriers,
        compositor::HazelCompositor,
        processes::ProcessEvent,
        stall_log::{Work, watch_event_loop_sleep},
    },
    lua::{
        api::wm::Wm,
        compositor_dir::{CompositorDirWatch, compositor_dir},
        object_data::DataOwner,
        runtime::HazelLua,
    },
};

pub mod animation;
pub mod backdrop;
pub mod backend_post_init;
pub mod blur;
pub mod capture;
pub mod client_program;
pub mod client_state;
pub mod clipboard;
pub mod commit_barriers;
pub mod compositor;
pub mod corner_cutout;
mod cursor_rendering;
pub mod drawing;
pub mod event_loop_turn;
pub mod fd_transfer;
pub mod focus;
pub mod gles_backed;
pub mod handlers;
#[cfg(test)]
pub mod headless_session;
pub mod input;
pub mod layer_properties;
pub mod locking;
pub mod lua_errors;
pub mod lua_loading;
pub mod output;
pub mod popups;
pub mod presentation;
pub mod processes;
pub mod protocol_states;
pub mod render;
pub mod screenshot;
pub mod session_lock;
pub mod shown_on_output;
pub mod stall_log;
pub mod window;

pub struct Hazel {
    pub start_time: Instant,
    pub display_handle: DisplayHandle,
    pub loop_signal: LoopSignal,
    pub compositor: HazelCompositor,
    pub commit_barriers: CommitBarriers,
    pub backend: Backend,
    pub lua: HazelLua,
    pub processes: processes::Processes,
    pub reload_requested: bool,
    compositor_dir_watch: Option<CompositorDirWatch>,
}

pub type HazelEventLoop = EventLoop<'static, Hazel>;

impl Hazel {
    pub fn new(event_loop: &mut HazelEventLoop, backend_kind: BackendKind) -> std::result::Result<Self, Box<dyn StdError>> {
        let display = Display::new().map_err(|e| Box::new(e) as Box<dyn StdError>)?;
        let display_handle = display.handle();
        let mut compositor = HazelCompositor::new(event_loop, &display_handle);
        compositor.listen_for_clients(event_loop)?;

        debug!("Creating backend...");

        let backend = match backend_kind {
            BackendKind::Tty => Backend::create_tty(&display_handle, &mut compositor.protocols.dmabuf_state, event_loop),
            BackendKind::Nested => Backend::create_winit(&display_handle, &mut compositor.protocols.dmabuf_state, event_loop),
        }?;

        debug!("Backend created: {backend:?}");

        compositor_dir()?;

        let mut this = Self::assemble(event_loop, display, compositor, backend)?;

        this.backend_post_init()?;

        debug!("Backend post-init completed");

        Ok(this)
    }

    fn assemble(
        event_loop: &mut HazelEventLoop,
        display: Display<Self>,
        compositor: HazelCompositor,
        backend: Backend,
    ) -> std::result::Result<Self, Box<dyn StdError>> {
        let display_handle = display.handle();
        event_loop
            .handle()
            .insert_source(Generic::new(display, Interest::READ, Mode::Level), |_, display, state| {
                GlobalHazel::execute(state, |hazel| {
                    // Safety: we don't drop the display
                    stall_log::warn_if_slow(Work::ClientRequests, || unsafe { display.get_mut().dispatch_clients(hazel) })
                })?;

                Ok(PostAction::Continue)
            })
            .map_err(|e| Box::new(e) as Box<dyn StdError>)?;

        debug!("Display source inserted into event loop");
        watch_event_loop_sleep(&event_loop.handle())?;

        Ok(Self {
            start_time: Instant::now(),
            display_handle,
            loop_signal: event_loop.get_signal(),
            compositor,
            commit_barriers: CommitBarriers::default(),
            lua: HazelLua::new_uninit(),
            backend,
            processes: processes::Processes::default(),
            reload_requested: false,
            compositor_dir_watch: None,
        })
    }

    pub fn wm(&self) -> Rc<Wm> {
        self.lua.wm.clone()
    }

    fn deliver_clipboard_events(&mut self) {
        let changes = self.compositor.clipboard.take_changes();
        let reads = self.compositor.clipboard.take_finished_reads();
        let clipboard = self.wm().clipboard.clone();
        clipboard.deliver_changes(&self.lua.lua, changes);
        clipboard.deliver_reads(&self.lua.lua, reads);
    }

    fn deliver_process_events(&mut self) {
        let wm = self.wm();
        let events = self.processes.poll(Instant::now());
        let exited: Vec<DataOwner> = events.iter().filter_map(ProcessEvent::exited_pid).map(DataOwner::Process).collect();
        for owner in &exited {
            self.ensure_object_data(owner);
        }
        for event in events {
            wm.processes.dispatch(&self.lua.lua, event);
        }
        for owner in &exited {
            self.drop_object_data(owner);
        }
    }

    pub fn run_scheduled_work(&mut self) {
        let now = self.start_time.elapsed().as_millis() as u64;
        self.wm().timers.fire_due(&self.lua.lua, now);
        self.deliver_clipboard_events();
        self.deliver_process_events();
        if std::mem::take(&mut self.reload_requested) {
            self.load_lua();
        }
    }
}

thread_local! {
    static HAZEL: Cell<Option<*mut Hazel>> = const { Cell::new(None) };
}

pub struct GlobalHazel;

struct RestoreGlobalHazel(Option<*mut Hazel>);

impl Drop for RestoreGlobalHazel {
    fn drop(&mut self) {
        HAZEL.with(|cell| cell.set(self.0));
    }
}

impl GlobalHazel {
    pub fn execute<R>(hazel: &mut Hazel, f: impl FnOnce(&mut Hazel) -> R) -> R {
        let ptr = std::ptr::from_mut::<Hazel>(hazel);
        let previous = HAZEL.with(|cell| cell.replace(Some(ptr)));
        let _restore = RestoreGlobalHazel(previous);
        f(hazel)
    }

    pub fn with<T>(f: impl FnOnce(&mut Hazel) -> T) -> mlua::Result<T> {
        Self::try_with(|hazel| Ok(f(hazel)))
    }

    pub fn try_with<T, F>(f: F) -> mlua::Result<T>
    where
        F: FnOnce(&mut Hazel) -> mlua::Result<T>,
    {
        HAZEL.with(|cell| {
            if let Some(ptr) = cell.get() {
                let hazel = unsafe { &mut *ptr };
                f(hazel)
            } else {
                error!("GlobalHazel accessed outside of execute");
                Err(mlua::Error::external("GlobalHazel accessed outside of execute"))
            }
        })
    }
}

#[macro_export]
macro_rules! with_hazel {
    ($var:ident => $expr:expr) => {
        $crate::core::GlobalHazel::with(|$var| $expr)
    };
}
