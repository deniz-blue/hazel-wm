use smithay::{
    desktop::Window,
    output::Output,
    reexports::{
        wayland_protocols_wlr::foreign_toplevel::v1::server::{
            zwlr_foreign_toplevel_handle_v1::{self, ZwlrForeignToplevelHandleV1},
            zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
        },
        wayland_server::{
            Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
            backend::{ClientId, GlobalId},
            protocol::wl_output::WlOutput,
        },
    },
};

use crate::{
    compositor::Hazel,
    window::{lua::Window as LuaWindow, mapping::is_mapped, shell_window::ShellWindow},
};

const VERSION: u32 = 2;
const STATE_MAXIMIZED: u32 = 0;
const STATE_MINIMIZED: u32 = 1;
const STATE_ACTIVATED: u32 = 2;
const STATE_FULLSCREEN: u32 = 3;

#[derive(Clone, Debug, PartialEq, Default)]
struct Snapshot {
    title: String,
    app_id: String,
    states: Vec<u32>,
    output: Option<Output>,
}

struct Instance {
    manager: ZwlrForeignToplevelManagerV1,
    handle: ZwlrForeignToplevelHandleV1,
    sent: Option<Snapshot>,
}

struct Entry {
    window: Window,
    instances: Vec<Instance>,
}

pub struct ForeignToplevelState {
    _global: GlobalId,
    managers: Vec<ZwlrForeignToplevelManagerV1>,
    entries: Vec<Entry>,
}

impl ForeignToplevelState {
    pub fn new(display: &DisplayHandle) -> Self {
        Self { _global: display.create_global::<Hazel, ZwlrForeignToplevelManagerV1, ()>(VERSION, ()), managers: vec![], entries: vec![] }
    }

    pub fn output_bound(&self, output: &Output, wl_output: &WlOutput) {
        for instance in self.entries.iter().flat_map(|entry| &entry.instances) {
            let is_on_it = instance.sent.as_ref().is_some_and(|sent| sent.output.as_ref() == Some(output));
            if is_on_it && instance.handle.id().same_client_as(&wl_output.id()) {
                instance.handle.output_enter(wl_output);
                instance.handle.done();
            }
        }
    }
}

impl GlobalDispatch<ZwlrForeignToplevelManagerV1, ()> for Hazel {
    fn bind(state: &mut Self, _: &DisplayHandle, _: &Client, resource: New<ZwlrForeignToplevelManagerV1>, (): &(), data_init: &mut DataInit<'_, Self>) {
        let manager = data_init.init(resource, ());
        state.compositor.protocols.foreign_toplevels.managers.push(manager);
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for Hazel {
    fn request(
        state: &mut Self,
        _: &Client,
        manager: &ZwlrForeignToplevelManagerV1,
        request: zwlr_foreign_toplevel_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if matches!(request, zwlr_foreign_toplevel_manager_v1::Request::Stop) {
            manager.finished();
            state.forget_foreign_manager(manager);
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, manager: &ZwlrForeignToplevelManagerV1, (): &()) {
        state.forget_foreign_manager(manager);
    }
}

impl Dispatch<ZwlrForeignToplevelHandleV1, u64> for Hazel {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &ZwlrForeignToplevelHandleV1,
        request: zwlr_foreign_toplevel_handle_v1::Request,
        window_id: &u64,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use zwlr_foreign_toplevel_handle_v1::Request;
        let Some(window) = state.compositor.windows().find(|w| LuaWindow((*w).clone()).id() == *window_id).cloned() else {
            return;
        };
        let (event, output) = match request {
            Request::SetMaximized => ("maximize_request", None),
            Request::UnsetMaximized => ("unmaximize_request", None),
            Request::SetMinimized => ("minimize_request", None),
            Request::UnsetMinimized => ("unminimize_request", None),
            Request::SetFullscreen { output } => ("fullscreen_request", output.as_ref().and_then(Output::from_resource)),
            Request::UnsetFullscreen => ("unfullscreen_request", None),
            Request::Activate { .. } => ("activation_request", None),
            Request::Close => {
                LuaWindow(window).close();
                return;
            }
            _ => return,
        };
        state.emit_toplevel_request(event, &window, output.as_ref());
    }

    fn destroyed(state: &mut Self, _: ClientId, handle: &ZwlrForeignToplevelHandleV1, _: &u64) {
        for entry in &mut state.compositor.protocols.foreign_toplevels.entries {
            entry.instances.retain(|instance| &instance.handle != handle);
        }
    }
}

impl Hazel {
    fn forget_foreign_manager(&mut self, manager: &ZwlrForeignToplevelManagerV1) {
        let state = &mut self.compositor.protocols.foreign_toplevels;
        state.managers.retain(|m| m != manager);
        for entry in &mut state.entries {
            entry.instances.retain(|instance| &instance.manager != manager);
        }
    }

    fn emit_toplevel_request(&self, event: &str, window: &Window, output: Option<&Output>) {
        match (event, output) {
            ("fullscreen_request", output) => {
                self.emit_window_event(window, event, output.map(crate::output::lua::Output::new));
            }
            ("activation_request", _) => self.emit_window_event(window, event, None::<u64>),
            _ => self.emit_window_event(window, event, ()),
        }
    }

    pub fn sync_foreign_toplevels(&mut self) {
        let state = &self.compositor.protocols.foreign_toplevels;
        if self.compositor.session_lock.is_active() || (state.managers.is_empty() && state.entries.is_empty()) {
            return;
        }
        let windows: Vec<Window> = self.compositor.windows().filter(|window| is_mapped(window) && window.is_shell_alive()).cloned().collect();
        let snapshots: Vec<Snapshot> = windows.iter().map(|w| self.toplevel_snapshot(w)).collect();
        let dh = self.display_handle.clone();
        let state = &mut self.compositor.protocols.foreign_toplevels;

        state.managers.retain(smithay::reexports::wayland_server::Resource::is_alive);
        state.entries.retain(|entry| {
            let open = windows.contains(&entry.window);
            if !open {
                for instance in &entry.instances {
                    instance.handle.closed();
                }
            }
            open
        });
        for window in &windows {
            if !state.entries.iter().any(|entry| &entry.window == window) {
                state.entries.push(Entry { window: window.clone(), instances: vec![] });
            }
        }
        let managers = state.managers.clone();
        for entry in &mut state.entries {
            let index = windows.iter().position(|w| w == &entry.window).unwrap_or_default();
            let snapshot = &snapshots[index];
            for manager in &managers {
                if entry.instances.iter().any(|i| &i.manager == manager) {
                    continue;
                }
                let Some(client) = manager.client() else { continue };
                let id = LuaWindow(entry.window.clone()).id();
                let Ok(handle) = client.create_resource::<ZwlrForeignToplevelHandleV1, u64, Self>(&dh, manager.version(), id) else {
                    continue;
                };
                manager.toplevel(&handle);
                entry.instances.push(Instance { manager: manager.clone(), handle, sent: None });
            }
            for instance in &mut entry.instances {
                send_changes(instance, snapshot);
            }
        }
    }

    fn toplevel_snapshot(&self, window: &Window) -> Snapshot {
        use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State;
        let flags = [
            (STATE_MAXIMIZED, self.compositor.window_has_state(window, State::Maximized)),
            (STATE_MINIMIZED, !self.compositor.is_window_visible(window)),
            (STATE_ACTIVATED, self.compositor.window_has_state(window, State::Activated)),
            (STATE_FULLSCREEN, self.compositor.window_has_state(window, State::Fullscreen)),
        ];
        let states = flags.into_iter().filter_map(|(code, set)| set.then_some(code)).collect();
        Snapshot {
            title: window.shell_title().unwrap_or_default(),
            app_id: window.shell_app_id().unwrap_or_default(),
            states,
            output: self.compositor.output_of_window(window),
        }
    }
}

fn send_changes(instance: &mut Instance, now: &Snapshot) {
    let before = instance.sent.clone().unwrap_or_default();
    if instance.sent.as_ref() == Some(now) {
        return;
    }
    let handle = &instance.handle;
    if before.title != now.title || instance.sent.is_none() {
        handle.title(now.title.clone());
    }
    if before.app_id != now.app_id || instance.sent.is_none() {
        handle.app_id(now.app_id.clone());
    }
    if before.output != now.output {
        if let (Some(old), Some(client)) = (&before.output, handle.client()) {
            for wl_output in old.client_outputs(&client) {
                handle.output_leave(&wl_output);
            }
        }
        if let (Some(new), Some(client)) = (&now.output, handle.client()) {
            for wl_output in new.client_outputs(&client) {
                handle.output_enter(&wl_output);
            }
        }
    }
    if before.states != now.states || instance.sent.is_none() {
        let bytes = now.states.iter().flat_map(|state| state.to_ne_bytes()).collect();
        handle.state(bytes);
    }
    handle.done();
    instance.sent = Some(now.clone());
}

#[cfg(test)]
mod tests {
    use wayland_client::{Connection, Dispatch, QueueHandle, event_created_child, protocol::wl_output::WlOutput};
    use wayland_protocols_wlr::foreign_toplevel::v1::client::{
        zwlr_foreign_toplevel_handle_v1::ZwlrForeignToplevelHandleV1,
        zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
    };

    use crate::compositor::headless_session::{HeadlessHazel, Recorded, TestClient, TestConnection};

    struct Taskbar;

    impl Dispatch<ZwlrForeignToplevelManagerV1, Taskbar> for TestClient {
        fn event(
            state: &mut Self,
            _: &ZwlrForeignToplevelManagerV1,
            event: zwlr_foreign_toplevel_manager_v1::Event,
            _: &Taskbar,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            state.received.push(format!("zwlr_foreign_toplevel_manager_v1.{event:?}"));
        }

        event_created_child!(TestClient, ZwlrForeignToplevelManagerV1, [
            zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, Recorded),
        ]);
    }

    fn count(client: &TestConnection, event: &str) -> usize {
        let event = format!("zwlr_foreign_toplevel_handle_v1.{event}");
        client.client.received.iter().filter(|received| received.starts_with(&event)).count()
    }

    #[test]
    fn a_taskbar_that_binds_an_output_late_learns_which_windows_are_on_it() {
        let mut server = HeadlessHazel::start();
        server.add_output("A", 800, 600);
        let mut application = server.connect();
        application.map_window(&mut server, (200, 150));
        let mut taskbar = server.connect();
        let _: WlOutput = taskbar.bind();
        let _: ZwlrForeignToplevelManagerV1 = taskbar.bind_as(Taskbar);
        taskbar.roundtrip(&mut server).unwrap();
        assert_eq!(count(&taskbar, "OutputEnter"), 1);

        server.add_output("B", 800, 600);
        server.execute(|hazel| hazel.lua.lua.load("wm.windows[1].box.position = Point(900, 100)").exec()).unwrap();
        server.turn();
        taskbar.roundtrip(&mut server).unwrap();
        assert_eq!(count(&taskbar, "OutputLeave"), 1);
        assert_eq!(count(&taskbar, "OutputEnter"), 1);

        let _: WlOutput = taskbar.bind_nth(1);
        taskbar.roundtrip(&mut server).unwrap();
        assert_eq!(count(&taskbar, "OutputEnter"), 2);
    }
}
