use std::{
    cell::RefCell,
    sync::atomic::{AtomicU64, Ordering},
};

use smithay::{
    desktop::{Window, WindowSurface},
    reexports::{
        wayland_protocols::xdg::{decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as DecorationMode, shell::server::xdg_toplevel::State},
        wayland_server::protocol::wl_surface::WlSurface,
    },
    utils::{Logical, Size},
    wayland::{
        compositor::with_states,
        seat::WaylandFocus,
        shell::xdg::{SurfaceCachedState, ToplevelSurface, XdgToplevelSurfaceData, XdgToplevelSurfaceRoleAttributes},
    },
};

use crate::window::size_configures;

struct LuaId(u64);

impl LuaId {
    fn next() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Default)]
struct LastShellNames {
    title: RefCell<Option<String>>,
    app_id: RefCell<Option<String>>,
}

pub trait ShellWindow {
    fn lua_id(&self) -> u64;
    fn root_surface(&self) -> Option<WlSurface>;
    fn is_shell_alive(&self) -> bool;
    fn last_known_title(&self) -> Option<String>;
    fn last_known_app_id(&self) -> Option<String>;
    fn remember_shell_names(&self);
    fn request_close(&self);
    fn has_shell_state(&self, state: State) -> bool;
    fn set_shell_state(&self, state: State, enabled: bool);
    fn shell_states(&self) -> Vec<State>;
    fn set_requested_size(&self, size: Option<Size<i32, Logical>>);
    fn requested_size(&self) -> Option<Size<i32, Logical>>;
    fn set_decoration_mode(&self, mode: Option<DecorationMode>);
    fn decoration_mode(&self) -> Option<DecorationMode>;
    fn send_initial_configure(&self);
    fn send_due_configure(&self);
    fn size_limits(&self) -> (Size<i32, Logical>, Size<i32, Logical>);
}

fn toplevel_of(window: &Window) -> &ToplevelSurface {
    let WindowSurface::Wayland(toplevel) = window.underlying_surface();
    toplevel
}

fn last_shell_names(window: &Window) -> &LastShellNames {
    window.user_data().get_or_insert(LastShellNames::default)
}

fn last_known_name(window: &Window, last: &RefCell<Option<String>>, current: fn(&XdgToplevelSurfaceRoleAttributes) -> &Option<String>) -> Option<String> {
    let toplevel = toplevel_of(window);
    if toplevel.alive() {
        let name = with_states(toplevel.wl_surface(), |states| {
            let attributes = states.data_map.get::<XdgToplevelSurfaceData>()?.lock().ok()?;
            current(&attributes).clone()
        });
        if name.is_some() {
            *last.borrow_mut() = name;
        }
    }
    last.borrow().clone()
}

impl ShellWindow for Window {
    fn lua_id(&self) -> u64 {
        self.user_data().get_or_insert(LuaId::next).0
    }

    fn root_surface(&self) -> Option<WlSurface> {
        self.wl_surface().map(std::borrow::Cow::into_owned)
    }

    fn is_shell_alive(&self) -> bool {
        toplevel_of(self).alive()
    }

    fn last_known_title(&self) -> Option<String> {
        last_known_name(self, &last_shell_names(self).title, |attributes| &attributes.title)
    }

    fn last_known_app_id(&self) -> Option<String> {
        last_known_name(self, &last_shell_names(self).app_id, |attributes| &attributes.app_id)
    }

    fn remember_shell_names(&self) {
        self.last_known_title();
        self.last_known_app_id();
    }

    fn request_close(&self) {
        toplevel_of(self).send_close();
    }

    fn has_shell_state(&self, state: State) -> bool {
        toplevel_of(self).with_pending_state(|pending| pending.states.contains(state))
    }

    fn set_shell_state(&self, state: State, enabled: bool) {
        toplevel_of(self).with_pending_state(|pending| {
            if enabled {
                pending.states.set(state);
            } else {
                pending.states.unset(state);
            }
        });
    }

    fn shell_states(&self) -> Vec<State> {
        toplevel_of(self).with_pending_state(|pending| pending.states.clone().into_iter().collect())
    }

    fn set_requested_size(&self, size: Option<Size<i32, Logical>>) {
        toplevel_of(self).with_pending_state(|pending| pending.size = size);
    }

    fn requested_size(&self) -> Option<Size<i32, Logical>> {
        toplevel_of(self).with_pending_state(|pending| pending.size)
    }

    fn set_decoration_mode(&self, mode: Option<DecorationMode>) {
        toplevel_of(self).with_pending_state(|pending| pending.decoration_mode = mode);
    }

    fn decoration_mode(&self) -> Option<DecorationMode> {
        toplevel_of(self).with_pending_state(|pending| pending.decoration_mode)
    }

    fn send_initial_configure(&self) {
        size_configures::send_initial_configure(self, toplevel_of(self));
    }

    fn send_due_configure(&self) {
        size_configures::send_due_configure(self, toplevel_of(self));
    }

    fn size_limits(&self) -> (Size<i32, Logical>, Size<i32, Logical>) {
        let toplevel = toplevel_of(self);
        if !toplevel.alive() {
            return (Size::default(), Size::default());
        }
        with_states(toplevel.wl_surface(), |states| {
            let mut cached = states.cached_state.get::<SurfaceCachedState>();
            let current = cached.current();
            (current.min_size, current.max_size)
        })
    }
}
