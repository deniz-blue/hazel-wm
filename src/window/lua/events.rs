use mlua::{AppDataRef, IntoLuaMulti, Lua};
use smithay::desktop::Window;

use crate::{
    compositor::Hazel,
    lua::{event_handler::ListenersById, event_list::EventList},
    window::lua::Window as LuaWindow,
};

pub const WINDOW_EVENTS: EventList = EventList::only(&[
    "first_content(window: Window)",
    "resized(window: Window)",
    "closed(window: Window)",
    "title_changed(window: Window)",
    "app_id_changed(window: Window)",
    "parent_changed(window: Window)",
    "focus(seat: Seat, focused: boolean, window: Window)",
    "bell(window: Window)",
    "move_request(request: WindowDragRequest, window: Window)",
    "resize_request(request: WindowDragRequest, window: Window)",
    "maximize_request(window: Window)",
    "unmaximize_request(window: Window)",
    "fullscreen_request(output: Output?, window: Window)",
    "unfullscreen_request(window: Window)",
    "minimize_request(window: Window)",
    "unminimize_request(window: Window)",
    "activation_request(token_age_ms: integer?, window: Window)",
    "decoration_request(window: Window)",
    "blur_request(request: WindowBlurRequest, window: Window)",
]);

pub struct WindowListeners(pub ListenersById);

impl WindowListeners {
    pub fn register(lua: &Lua) {
        lua.set_app_data(Self(ListenersById::new("window", WINDOW_EVENTS)));
    }

    pub fn of(lua: &Lua) -> mlua::Result<AppDataRef<'_, Self>> {
        lua.app_data_ref::<Self>().ok_or_else(|| mlua::Error::external("window listeners are not registered in this Lua state"))
    }
}

impl Hazel {
    pub fn emit_window_event(&self, window: &Window, event_name: &str, args: impl IntoLuaMulti) {
        let lua = &self.lua.lua;
        if let Ok(listeners) = WindowListeners::of(lua) {
            let source = LuaWindow(window.clone());
            let _ = listeners.0.emit(lua, source.id(), event_name, args, source);
        }
    }

    pub fn forget_window_listeners(&self, window: &Window) {
        if let Ok(listeners) = WindowListeners::of(&self.lua.lua) {
            listeners.0.forget(LuaWindow(window.clone()).id());
        }
    }
}

#[cfg(test)]
mod tests {
    use mlua::Function;

    use super::*;

    #[test]
    fn a_window_event_reaches_only_that_windows_listeners() {
        let lua = Lua::new();
        WindowListeners::register(&lua);
        lua.load("heard = {}").exec().unwrap();
        let record: Function = lua.load("return function(name) table.insert(heard, name) end").eval().unwrap();
        let listeners = WindowListeners::of(&lua).unwrap();
        listeners.0.listen(&lua, 1, "closed".into(), record.clone()).unwrap();
        listeners.0.listen(&lua, 2, "closed".into(), record).unwrap();
        listeners.0.emit(&lua, 1, "closed", (), "one").unwrap();
        listeners.0.forget(2);
        listeners.0.emit(&lua, 2, "closed", (), "two").unwrap();
        let heard: Vec<String> = lua.load("return heard").eval().unwrap();
        assert_eq!(heard, ["one"]);
    }

    #[test]
    fn the_window_comes_after_the_other_arguments() {
        let lua = Lua::new();
        WindowListeners::register(&lua);
        let record: Function = lua.load("return function(...) heard = table.concat({ ... }, ' ') end").eval().unwrap();
        let listeners = WindowListeners::of(&lua).unwrap();
        listeners.0.listen(&lua, 1, "focus".into(), record).unwrap();
        listeners.0.emit(&lua, 1, "focus", ("seat", true.to_string()), "window").unwrap();
        let heard: String = lua.load("return heard").eval().unwrap();
        assert_eq!(heard, "seat true window");
    }

    #[test]
    fn an_event_name_a_window_does_not_have_is_refused() {
        let lua = Lua::new();
        WindowListeners::register(&lua);
        let handler: Function = lua.load("return function() end").eval().unwrap();
        let error = WindowListeners::of(&lua).unwrap().0.listen(&lua, 1, "mapped".into(), handler).unwrap_err();
        assert!(error.to_string().contains("first_content"));
    }
}
