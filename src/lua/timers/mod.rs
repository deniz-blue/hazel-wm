pub mod schedule;

use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

use mlua::{Function, Lua, RegistryKey, UserData};

use crate::{
    compositor::GlobalHazel,
    lua::{
        callback_errors::report_callback_error,
        instruction_budget::run_lua_entry,
        timers::schedule::{TimerRepeat, TimerSchedule},
        typedefs::typed_registration::{GlobalClass, TypedMethods},
        userdata::{metamethods::add_text_metamethods, unknown_fields::add_unknown_field_errors},
    },
    stall_log::{self, Wakeup, Work},
};

#[derive(Default)]
pub struct LuaTimers {
    schedule: RefCell<TimerSchedule>,
    callbacks: RefCell<HashMap<u64, RegistryKey>>,
}

impl LuaTimers {
    fn add(&self, lua: &Lua, now_ms: u64, delay_ms: u64, repeat: TimerRepeat, callback: Function) -> mlua::Result<u64> {
        let key = lua.create_registry_value(callback)?;
        let id = self.schedule.borrow_mut().add(now_ms, delay_ms, repeat);
        self.callbacks.borrow_mut().insert(id, key);
        Ok(id)
    }

    fn cancel(&self, lua: &Lua, id: u64) -> bool {
        let cancelled = self.schedule.borrow_mut().cancel(id);
        if let Some(key) = self.callbacks.borrow_mut().remove(&id) {
            let _ = lua.remove_registry_value(key);
        }
        cancelled
    }

    pub fn fire_due(&self, lua: &Lua, now_ms: u64) {
        if let Some(due_ms) = self.schedule.borrow().earliest_due_ms() {
            stall_log::warn_if_late(Wakeup::LuaTimer, Duration::from_millis(now_ms.saturating_sub(due_ms)));
        }
        let due = self.schedule.borrow_mut().take_due(now_ms);
        for timer in due {
            let Some(callback) = self.callback_for(lua, timer.id, timer.repeat) else {
                continue;
            };
            if let Err(e) = stall_log::warn_if_slow(Work::LuaTimerCallback, || run_lua_entry(lua, "timer", || callback.call::<()>(()))) {
                report_callback_error(lua, "Error in timer callback", &e);
            }
        }
    }

    fn callback_for(&self, lua: &Lua, id: u64, repeat: TimerRepeat) -> Option<Function> {
        if repeat == TimerRepeat::Repeating {
            let callbacks = self.callbacks.borrow();
            return lua.registry_value(callbacks.get(&id)?).ok();
        }
        let key = self.callbacks.borrow_mut().remove(&id)?;
        let callback = lua.registry_value(&key).ok();
        let _ = lua.remove_registry_value(key);
        callback
    }
}

pub struct Timer {
    id: u64,
    timers: Rc<LuaTimers>,
}

impl UserData for Timer {
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Timer");
        add_text_metamethods(methods, |_, this| Ok(format!("Timer({})", this.id)));
        methods.add_typed_method("cancel(): boolean", |lua, this, (): ()| Ok(this.timers.cancel(lua, this.id)));
    }
}

fn now_ms() -> mlua::Result<u64> {
    GlobalHazel::try_with(|hazel| Ok(hazel.start_time.elapsed().as_millis() as u64))
}

fn start(lua: &Lua, timers: &Rc<LuaTimers>, delay_ms: f64, callback: Function, repeat: TimerRepeat) -> mlua::Result<Timer> {
    let delay = delay_ms.max(0.0) as u64;
    let id = timers.add(lua, now_ms()?, delay, repeat, callback)?;
    Ok(Timer { id, timers: timers.clone() })
}

pub fn register(lua: &Lua, timers: Rc<LuaTimers>) -> mlua::Result<()> {
    let timer = GlobalClass::new(lua, "Timer")?;
    let after = timers.clone();
    timer.add_function(
        "after(delay_ms: number, callback: fun()): Timer # Runs `callback` once, `delay_ms` from now.",
        move |lua, (delay_ms, callback): (f64, Function)| start(lua, &after, delay_ms, callback, TimerRepeat::Once),
    )?;
    timer.add_function(
        "every(interval_ms: number, callback: fun()): Timer # Runs `callback` every `interval_ms` until the timer is cancelled.",
        move |lua, (interval_ms, callback): (f64, Function)| start(lua, &timers, interval_ms, callback, TimerRepeat::Repeating),
    )?;
    timer.add_function("now(): integer # Milliseconds since the compositor started.", |_, ()| now_ms())?;
    timer.install()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counting_lua() -> (Lua, Rc<LuaTimers>) {
        let lua = Lua::new();
        lua.load("count = 0").exec().unwrap();
        (lua, Rc::new(LuaTimers::default()))
    }

    fn bump(lua: &Lua) -> Function {
        lua.load("return function() count = count + 1 end").eval().unwrap()
    }

    fn count(lua: &Lua) -> i64 {
        lua.globals().get("count").unwrap()
    }

    #[test]
    fn a_one_shot_callback_runs_once_and_is_dropped() {
        let (lua, timers) = counting_lua();
        timers.add(&lua, 0, 10, TimerRepeat::Once, bump(&lua)).unwrap();
        timers.fire_due(&lua, 9);
        assert_eq!(count(&lua), 0);
        timers.fire_due(&lua, 10);
        timers.fire_due(&lua, 100);
        assert_eq!(count(&lua), 1);
        assert!(timers.callbacks.borrow().is_empty());
    }

    #[test]
    fn a_repeating_callback_keeps_running_until_cancelled() {
        let (lua, timers) = counting_lua();
        let id = timers.add(&lua, 0, 10, TimerRepeat::Repeating, bump(&lua)).unwrap();
        timers.fire_due(&lua, 10);
        timers.fire_due(&lua, 20);
        assert_eq!(count(&lua), 2);
        assert!(timers.cancel(&lua, id));
        timers.fire_due(&lua, 30);
        assert_eq!(count(&lua), 2);
    }

    #[test]
    fn a_callback_may_cancel_a_timer_that_is_due_in_the_same_batch() {
        let (lua, timers) = counting_lua();
        let second = Rc::new(RefCell::new(0));
        let cancel_second = {
            let timers = timers.clone();
            let second = second.clone();
            lua.create_function(move |lua, ()| {
                timers.cancel(lua, *second.borrow());
                Ok(())
            })
            .unwrap()
        };
        timers.add(&lua, 0, 5, TimerRepeat::Once, cancel_second).unwrap();
        *second.borrow_mut() = timers.add(&lua, 0, 6, TimerRepeat::Once, bump(&lua)).unwrap();
        timers.fire_due(&lua, 10);
        assert_eq!(count(&lua), 0);
    }

    #[test]
    fn a_failing_callback_does_not_stop_the_others() {
        let (lua, timers) = counting_lua();
        let failing: Function = lua.load("return function() error('boom') end").eval().unwrap();
        timers.add(&lua, 0, 1, TimerRepeat::Once, failing).unwrap();
        timers.add(&lua, 0, 2, TimerRepeat::Once, bump(&lua)).unwrap();
        timers.fire_due(&lua, 5);
        assert_eq!(count(&lua), 1);
    }
}
