use std::{cell::RefCell, collections::HashMap, rc::Rc};

use mlua::{Function, IntoLua, IntoLuaMulti, Lua, RegistryKey, UserData, Value};
use tracing::error;

use crate::{core::GlobalHazel, lua::instruction_budget::run_lua_entry};

#[derive(Default)]
struct Listeners {
    next_id: u64,
    by_event: HashMap<String, Vec<(u64, RegistryKey)>>,
    source: Option<RegistryKey>,
}

#[derive(Default, Clone)]
pub struct LuaEventHandler {
    listeners: Rc<RefCell<Listeners>>,
}

impl LuaEventHandler {
    pub fn new() -> Self {
        Default::default()
    }

    pub fn set_source(&self, lua: &Lua, source: impl IntoLua) -> mlua::Result<()> {
        let key = lua.create_registry_value(source)?;
        self.listeners.borrow_mut().source = Some(key);
        Ok(())
    }

    pub fn add_function(&self, lua: &Lua, event_name: String, handler: Function) -> mlua::Result<Function> {
        let key = lua.create_registry_value(handler)?;
        let id = {
            let mut listeners = self.listeners.borrow_mut();
            listeners.next_id += 1;
            let id = listeners.next_id;
            listeners.by_event.entry(event_name.clone()).or_default().push((id, key));
            id
        };
        let listeners = Rc::downgrade(&self.listeners);
        lua.create_function(move |lua, ()| {
            let Some(listeners) = listeners.upgrade() else { return Ok(()) };
            let removed = {
                let mut listeners = listeners.borrow_mut();
                let Some(handlers) = listeners.by_event.get_mut(&event_name) else { return Ok(()) };
                handlers.iter().position(|(handler_id, _)| *handler_id == id).map(|index| handlers.remove(index).1)
            };
            if let Some(key) = removed {
                lua.remove_registry_value(key)?;
            }
            Ok(())
        })
    }

    pub fn emit_with<A: IntoLuaMulti>(&self, lua: &Lua, event_name: String, args: A) -> mlua::Result<()> {
        let mut args = args.into_lua_multi(lua)?;
        if let Some(key) = &self.listeners.borrow().source {
            args.push_back(lua.registry_value::<Value>(key)?);
        }
        let handlers: Vec<Function> = self
            .listeners
            .borrow()
            .by_event
            .get(&event_name)
            .into_iter()
            .flatten()
            .filter_map(|(_, key)| lua.registry_value::<Function>(key).ok())
            .collect();
        for handler in handlers {
            if let Err(e) = run_lua_entry(lua, &event_name, || handler.call::<mlua::Value>(args.clone())) {
                error!("Error occurred while calling event handler for event: {}", event_name);
                error!("Error details: {}", e);
            }
        }
        Ok(())
    }

    pub fn emit<A: IntoLuaMulti>(&self, event_name: String, args: A) -> mlua::Result<()> {
        GlobalHazel::try_with(|hazel| self.emit_with(&hazel.lua.lua, event_name, args))
    }
}

pub struct ListenersById {
    owner: &'static str,
    event_names: &'static [&'static str],
    handlers: RefCell<HashMap<u64, LuaEventHandler>>,
}

impl ListenersById {
    pub fn new(owner: &'static str, event_names: &'static [&'static str]) -> Self {
        Self { owner, event_names, handlers: Default::default() }
    }

    pub fn listen(&self, lua: &Lua, id: u64, event_name: String, handler: Function) -> mlua::Result<Function> {
        check_event_name(&format!("a {}", self.owner), self.event_names, &event_name)?;
        let events = self.handlers.borrow_mut().entry(id).or_default().clone();
        events.add_function(lua, event_name, handler)
    }

    pub fn emit(&self, lua: &Lua, id: u64, event_name: &str, args: impl IntoLuaMulti, source: impl IntoLua) -> mlua::Result<()> {
        let Some(events) = self.handlers.borrow().get(&id).cloned() else { return Ok(()) };
        let mut args = args.into_lua_multi(lua)?;
        args.push_back(source.into_lua(lua)?);
        events.emit_with(lua, event_name.to_owned(), args)
    }

    pub fn forget(&self, id: u64) {
        self.handlers.borrow_mut().remove(&id);
    }
}

pub fn check_event_name(owner: &str, event_names: &[&str], event_name: &str) -> mlua::Result<()> {
    if event_names.contains(&event_name) {
        return Ok(());
    }
    Err(mlua::Error::external(format!("{owner} has no {event_name:?} event; its events are {}", event_names.join(", "))))
}

pub trait LuaEventSource {
    fn events(&self) -> &LuaEventHandler;
}

impl UserData for LuaEventHandler {
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("on", |lua, this, (event_name, handler): (String, Function)| {
            this.add_function(lua, event_name, handler)
        });
    }
}

#[macro_export]
macro_rules! impl_lua_event_source {
    ($t:ident) => {
        impl $crate::lua::event_handler::LuaEventSource for $t {
            fn events(&self) -> &crate::lua::event_handler::LuaEventHandler {
                &self.events
            }
        }
    };
}

#[macro_export]
macro_rules! impl_lua_event_handler {
    ($methods:ident, $owner:literal, $event_names:expr) => {
        $methods.add_method(
            "on",
            |lua: &mlua::Lua, this, (event_name, handler): (String, mlua::Function)| {
                use $crate::lua::event_handler::LuaEventSource;
                $crate::lua::event_handler::check_event_name($owner, $event_names, &event_name)?;
                this.events().add_function(lua, event_name, handler)
            },
        );
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unlistened_handler_is_not_called_again_and_the_others_are() {
        let lua = Lua::new();
        lua.load("first, second = 0, 0").exec().unwrap();
        let events = LuaEventHandler::new();
        let bump = |name: &str| lua.load(format!("return function() {name} = {name} + 1 end")).eval::<Function>().unwrap();
        let unlisten = events.add_function(&lua, "tick".into(), bump("first")).unwrap();
        events.add_function(&lua, "tick".into(), bump("second")).unwrap();
        events.emit_with(&lua, "tick".into(), ()).unwrap();
        unlisten.call::<()>(()).unwrap();
        unlisten.call::<()>(()).unwrap();
        events.emit_with(&lua, "tick".into(), ()).unwrap();
        let counts: (i64, i64) = lua.load("return first, second").eval().unwrap();
        assert_eq!(counts, (1, 2));
    }
}
