use std::{path::PathBuf, time::Instant};

use smithay::desktop::layer_map_for_output;
use tracing::{error, info, warn};

use crate::{
    core::{Hazel, handlers::layer_shell::layer_has_content, lua_errors::first_line_of_lua_error, window::mapping::is_mapped},
    lua::{
        api::{layers::Layer as LuaLayer, output::Output as LuaOutput, window::Window as LuaWindow},
        compositor_dir::{CompositorDirWatch, ConfigNotFound, compositor_dir},
        reload_snapshot::ReloadSnapshot,
        runtime::HazelLua,
    },
};

impl Hazel {
    pub fn load_lua(&mut self) {
        self.watch_compositor_dir();
        self.load_lua_from(compositor_dir());
    }

    pub fn load_lua_from(&mut self, dir: Result<PathBuf, ConfigNotFound>) {
        let is_reload = self.lua.loaded;
        if is_reload {
            let _ = self.wm().events.emit("unload", ());
        }
        let carried = match ReloadSnapshot::take(&self.lua.lua, &|owner| self.object_outlives_reload(owner)) {
            Ok(carried) => carried,
            Err(e) => {
                error!("Not reloading, the data cannot be carried over: {e}");
                self.record_failed_load("Not reloading, the data cannot be carried over: ", &e);
                return;
            }
        };
        let stale_processes = self.processes.observed_pids();
        let previous_drawables = self.compositor.drawing.take_all();
        let previous_cursors = self.take_cursor_settings();
        self.compositor.drawing.images.clear();
        let loaded = dir.map_err(mlua::Error::external).and_then(|dir| HazelLua::load(&dir, carried, is_reload, self.compositor.lua_errors.clone()));
        let next = match loaded {
            Ok(next) => next,
            Err(e) => {
                error!("Error loading Lua, keeping the current one: {e}");
                self.record_failed_load("", &e);
                self.compositor.drawing.restore_all(previous_drawables);
                self.restore_cursor_settings(previous_cursors);
                return;
            }
        };
        self.release_pointer_grabs();
        self.processes.drop_observers_on_reload(&stale_processes);
        self.lua = next;
        self.compositor.lua_errors.borrow_mut().record_successful_load(Instant::now());
        self.announce_existing_outputs();
        self.announce_existing_windows();
        self.announce_existing_layers();
        self.announce_existing_devices();
        let _ = self.wm().events.emit("ready", ());
        info!("{} Lua", if is_reload { "Reloaded" } else { "Loaded" });
    }

    fn record_failed_load(&self, heading: &str, error: &mlua::Error) {
        let line = format!("{heading}{}", first_line_of_lua_error(error, &compositor_dir().unwrap_or_default()));
        self.compositor.lua_errors.borrow_mut().record_failed_load(line, format!("{heading}{error}"), Instant::now());
    }

    fn watch_compositor_dir(&mut self) {
        let Ok(dir) = compositor_dir() else { return };
        if self.compositor_dir_watch.as_ref().is_some_and(|watch| watch.dir == dir) {
            return;
        }
        if let Some(previous) = self.compositor_dir_watch.take() {
            self.compositor.loop_handle.remove(previous.token);
        }
        match CompositorDirWatch::start(&self.compositor.loop_handle, dir.clone()) {
            Ok(watch) => self.compositor_dir_watch = Some(watch),
            Err(e) => warn!("Not reloading on changes to {}: {e}", dir.display()),
        }
    }

    fn announce_existing_outputs(&self) {
        for output in self.compositor.space.outputs() {
            let _ = self.wm().outputs.events.emit("added", LuaOutput::new(output));
        }
    }

    fn announce_existing_windows(&self) {
        for window in self.compositor.all_windows() {
            let _ = self.wm().windows.events.emit("new_window", LuaWindow(window.clone()));
            if is_mapped(&window) {
                self.emit_window_event(&window, "first_content", ());
            }
        }
    }

    fn announce_existing_layers(&self) {
        let layers: Vec<_> = self.compositor.space.outputs().flat_map(|output| layer_map_for_output(output).layers().cloned().collect::<Vec<_>>()).collect();
        for layer in layers {
            let _ = self.wm().layers.events.emit("new_layer", LuaLayer(layer.clone()));
            if layer_has_content(&layer) {
                self.emit_layer_event(&layer, "first_content", ());
            }
        }
    }

    fn release_pointer_grabs(&mut self) {
        let pointers: Vec<_> = self.compositor.pointers.keys().cloned().collect();
        for pointer in pointers {
            self.release_pointer_grab(&pointer);
        }
    }
}
