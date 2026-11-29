use mlua::{AppDataRef, IntoLuaMulti, Lua};
use smithay::desktop::Window;

use crate::{
    core::Hazel,
    lua::{api::wm_windows::Window as LuaWindow, event_handler::ListenersById},
};

pub const WINDOW_EVENT_NAMES: &[&str] = &[
    "first_content",
    "resized",
    "closed",
    "title_changed",
    "app_id_changed",
    "parent_changed",
    "focus",
    "bell",
    "move_request",
    "resize_request",
    "maximize_request",
    "unmaximize_request",
    "fullscreen_request",
    "unfullscreen_request",
    "minimize_request",
    "unminimize_request",
    "activation_request",
    "decoration_request",
];

pub struct WindowListeners(pub ListenersById);

impl WindowListeners {
    pub fn register(lua: &Lua) {
        lua.set_app_data(Self(ListenersById::new("window", WINDOW_EVENT_NAMES)));
    }

    pub fn of(lua: &Lua) -> mlua::Result<AppDataRef<'_, Self>> {
        lua.app_data_ref::<Self>()
            .ok_or_else(|| mlua::Error::external("window listeners are not registered in this Lua state"))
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
