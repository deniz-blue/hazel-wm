use std::{cell::RefCell, collections::HashMap, marker::PhantomData, rc::Rc};

use mlua::{AppDataRef, Function, IntoLua, IntoLuaMulti, Lua, MultiValue, RegistryKey, UserDataMethods, Value};

use crate::{
    compositor::GlobalHazel,
    lua::{callback_errors::report_callback_error, event_list::EventList, instruction_budget::run_lua_entry, typedefs::typed_registration::TypedMethods},
    stall_log::{self, Work},
};

#[derive(Default)]
struct Listeners {
    next_id: u64,
    by_event: HashMap<String, Vec<(u64, RegistryKey)>>,
    source: Option<RegistryKey>,
}

#[derive(Clone)]
pub struct LuaEventHandler {
    owner: &'static str,
    listeners: Rc<RefCell<Listeners>>,
}

impl LuaEventHandler {
    pub fn new(owner: &'static str) -> Self {
        Self { owner, listeners: Rc::default() }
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

    pub fn has_listeners(&self, event_name: &str) -> bool {
        self.listeners.borrow().by_event.get(event_name).is_some_and(|handlers| !handlers.is_empty())
    }

    pub fn emit_with<A: IntoLuaMulti>(&self, lua: &Lua, event_name: &str, args: A) -> mlua::Result<()> {
        let mut args = args.into_lua_multi(lua)?;
        if let Some(key) = &self.listeners.borrow().source {
            args.push_back(lua.registry_value::<Value>(key)?);
        }
        let handlers: Vec<Function> =
            self.listeners.borrow().by_event.get(event_name).into_iter().flatten().filter_map(|(_, key)| lua.registry_value::<Function>(key).ok()).collect();
        if !handlers.is_empty() {
            stall_log::warn_if_slow(Work::LuaEvent { owner: self.owner, event: event_name }, || call_each(lua, event_name, handlers, &args));
        }
        Ok(())
    }

    pub fn emit<A: IntoLuaMulti>(&self, event_name: &str, args: A) -> mlua::Result<()> {
        GlobalHazel::try_with(|hazel| self.emit_with(&hazel.lua.lua, event_name, args))
    }
}

fn call_each(lua: &Lua, event_name: &str, handlers: Vec<Function>, args: &MultiValue) {
    for handler in handlers {
        if let Err(e) = run_lua_entry(lua, event_name, || handler.call::<mlua::Value>(args.clone())) {
            report_callback_error(lua, &format!("Error in the {event_name} event handler"), &e);
        }
    }
}

pub trait Listened: 'static {
    const KIND: &'static str;
    const EVENTS: EventList;
}

pub struct ListenersById<T> {
    handlers: RefCell<HashMap<u64, LuaEventHandler>>,
    listened: PhantomData<T>,
}

impl<T: Listened> ListenersById<T> {
    pub fn register(lua: &Lua) {
        lua.set_app_data(Self { handlers: RefCell::default(), listened: PhantomData });
    }

    pub fn of(lua: &Lua) -> mlua::Result<AppDataRef<'_, Self>> {
        lua.app_data_ref::<Self>().ok_or_else(|| mlua::Error::external(format!("{} listeners are not registered in this Lua state", T::KIND)))
    }

    pub fn listen(&self, lua: &Lua, id: u64, event_name: String, handler: Function) -> mlua::Result<Function> {
        T::EVENTS.check(&format!("a {}", T::KIND), &event_name)?;
        let events = self.handlers.borrow_mut().entry(id).or_insert_with(|| LuaEventHandler::new(T::KIND)).clone();
        events.add_function(lua, event_name, handler)
    }

    pub fn emit(&self, lua: &Lua, id: u64, event_name: &str, args: impl IntoLuaMulti, source: impl IntoLua) -> mlua::Result<()> {
        let Some(events) = self.handlers.borrow().get(&id).cloned() else { return Ok(()) };
        let mut args = args.into_lua_multi(lua)?;
        args.push_back(source.into_lua(lua)?);
        events.emit_with(lua, event_name, args)
    }

    pub fn forget(&self, id: u64) {
        self.handlers.borrow_mut().remove(&id);
    }
}

pub fn add_checked_events<T: 'static, M>(methods: &mut M, owner: &'static str, events: EventList, handler_of: fn(&T) -> &LuaEventHandler)
where
    M: UserDataMethods<T>,
{
    methods.add_events(events, move |lua, this, event_name, handler| {
        events.check(owner, &event_name)?;
        handler_of(this).add_function(lua, event_name, handler)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unlistened_handler_is_not_called_again_and_the_others_are() {
        let lua = Lua::new();
        lua.load("first, second = 0, 0").exec().unwrap();
        let events = LuaEventHandler::new("wm");
        let bump = |name: &str| lua.load(format!("return function() {name} = {name} + 1 end")).eval::<Function>().unwrap();
        let unlisten = events.add_function(&lua, "tick".into(), bump("first")).unwrap();
        events.add_function(&lua, "tick".into(), bump("second")).unwrap();
        events.emit_with(&lua, "tick", ()).unwrap();
        unlisten.call::<()>(()).unwrap();
        unlisten.call::<()>(()).unwrap();
        events.emit_with(&lua, "tick", ()).unwrap();
        let counts: (i64, i64) = lua.load("return first, second").eval().unwrap();
        assert_eq!(counts, (1, 2));
    }
}
