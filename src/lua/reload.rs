use std::{path::PathBuf, rc::Rc, time::Instant};

use smithay::desktop::layer_map_for_output;
use tracing::{error, info, warn};

use crate::{
    compositor::Hazel,
    drawing::{
        drawable::{Drawable, DrawableParent},
        store::{ParentDrawables, SharedDrawable},
    },
    layers::{layer_shell::layer_has_content, lua::Layer as LuaLayer},
    lua::{
        compositor_dir::{CompositorDirWatch, ConfigNotFound, compositor_dir},
        errors::first_line_of_lua_error,
        object_data::DataOwner,
        reload_snapshot::{LeftOutData, ReloadSnapshot},
        runtime::HazelLua,
    },
    output::lua::Output as LuaOutput,
    stall_log::{self, Work},
    window::{lua::Window as LuaWindow, mapping::is_mapped},
};

struct DrawablesBeforeReload {
    lists: Vec<ParentDrawables>,
    carried_contents: Vec<(SharedDrawable, Drawable)>,
}

impl Hazel {
    pub fn load_lua(&mut self) {
        self.watch_compositor_dir();
        self.load_lua_from(compositor_dir());
    }

    pub fn load_lua_from(&mut self, dir: Result<PathBuf, ConfigNotFound>) {
        let work = if self.lua.loaded { Work::ConfigReload } else { Work::ConfigLoad };
        stall_log::warn_if_slow(work, || {
            self.compositor.drawing.images.drop_idle_render_buffers();
            self.replace_lua(dir);
            self.compositor.drawing.images.drop_images_held_only_by_the_cache();
            return_freed_heap_to_the_kernel();
        });
    }

    fn replace_lua(&mut self, dir: Result<PathBuf, ConfigNotFound>) {
        let is_reload = self.lua.loaded;
        if is_reload {
            let _ = self.wm().events.emit("unload", ());
        }
        let (carried, left_out) = match ReloadSnapshot::take(&self.lua.lua, &|owner| self.object_outlives_reload(owner)) {
            Ok(taken) => taken,
            Err(e) => {
                error!("Not reloading, the data cannot be carried over: {e}");
                self.record_failed_load("Not reloading, the data cannot be carried over: ", &e);
                return;
            }
        };
        let stale_processes = self.processes.observed_pids();
        let previous_drawables = self.unlist_drawables_except(&carried.drawables());
        let previous_cursors = self.take_cursor_settings();
        let loaded = dir.map_err(mlua::Error::external).and_then(|dir| HazelLua::load(&dir, carried, is_reload, self.compositor.lua_errors.clone()));
        let next = match loaded {
            Ok(next) => next,
            Err(e) => {
                error!("Error loading Lua, keeping the current one: {e}");
                self.record_failed_load("", &e);
                self.restore_drawables(previous_drawables);
                self.restore_cursor_settings(previous_cursors);
                return;
            }
        };
        self.release_pointer_grabs();
        self.processes.drop_observers_on_reload(&stale_processes);
        self.lua = next;
        self.compositor.lua_errors.borrow_mut().record_successful_load(Instant::now());
        self.report_left_out_data(&left_out);
        self.announce_existing_outputs();
        self.announce_existing_windows();
        self.announce_existing_layers();
        self.announce_existing_devices();
        self.ask_again_about_waiting_virtual_devices();
        let _ = self.wm().events.emit("ready", ());
        info!("{} Lua", if is_reload { "Reloaded" } else { "Loaded" });
    }

    fn unlist_drawables_except(&mut self, carried: &[SharedDrawable]) -> DrawablesBeforeReload {
        let carried_contents = carried.iter().map(|drawable| (drawable.clone(), drawable.borrow().clone())).collect();
        let remaining: Vec<DrawableParent> = self.compositor.drawing.parents().filter(|parent| self.has_drawable_parent(parent)).cloned().collect();
        let lists =
            self.compositor.drawing.keep_only(|parent, drawable| remaining.contains(parent) && carried.iter().any(|carried| Rc::ptr_eq(carried, drawable)));
        DrawablesBeforeReload { lists, carried_contents }
    }

    fn restore_drawables(&mut self, before: DrawablesBeforeReload) {
        for (drawable, contents) in before.carried_contents {
            *drawable.borrow_mut() = contents;
        }
        self.compositor.drawing.restore_all(before.lists);
    }

    fn has_drawable_parent(&self, parent: &DrawableParent) -> bool {
        match parent {
            DrawableParent::Desktop | DrawableParent::Container(_) => true,
            DrawableParent::Output(output) => self.has_object(&DataOwner::Output(output.clone())),
            DrawableParent::Window(window) => {
                self.has_object(&DataOwner::Window(window.clone())) || self.compositor.closing_windows.windows.iter().any(|closing| closing.window == *window)
            }
            DrawableParent::Cursor(pointer) => self.compositor.pointers.contains_key(pointer),
        }
    }

    fn report_left_out_data(&self, left_out: &LeftOutData) {
        let Some(first) = left_out.first() else { return };
        warn!("Left out of the reload: {}", left_out.join("; "));
        let line = match left_out.len() {
            1 => format!("Left out of the reload: {first}"),
            count => format!("Left out of the reload: {first}, and {} more", count - 1),
        };
        self.compositor.lua_errors.borrow_mut().add_callback_error(line, format!("Left out of the reload:\n{}", left_out.join("\n")), Instant::now());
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
        let outputs: Vec<_> = self.compositor.space.outputs().cloned().collect();
        for output in outputs {
            let _ = self.wm().outputs.events.emit("added", LuaOutput::new(&output));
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

#[cfg(target_env = "gnu")]
fn return_freed_heap_to_the_kernel() {
    // glibc keeps freed pages inside its heap mapped until malloc_trim, which is safe to call from any thread.
    unsafe { libc::malloc_trim(0) };
}

#[cfg(not(target_env = "gnu"))]
fn return_freed_heap_to_the_kernel() {}
