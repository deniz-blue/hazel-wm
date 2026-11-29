use std::{
    cell::{Cell, RefCell},
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    rc::Rc,
};

use mlua::{HookTriggers, IntoLua, Lua, VmState};

use crate::lua::{event_handler::LuaEventHandler, typedefs::TableShape};

pub const DEFAULT_INSTRUCTION_BUDGET: u64 = 500_000;
pub const MINIMUM_INSTRUCTION_BUDGET: u64 = INSTRUCTIONS_PER_CHECK as u64;
const INSTRUCTIONS_PER_CHECK: u32 = 1000;
pub const OVERRUN_EVENT: &str = "overrun";

pub const OVERRUN_INFO: TableShape = TableShape {
    name: "OverrunInfo",
    description: Some("What wm:on(\"overrun\") gets after a call into Lua ran over wm.instruction_budget and was stopped."),
    fields: &[
        "source: string # \"config\", \"timer\", \"socket\", \"process\", \"clipboard\" or the event name",
        "traceback: string # where the call was when it was stopped",
        "instructions: integer # counted in steps of 1000",
    ],
};

struct BudgetExceeded;

pub struct Overrun {
    pub source: String,
    pub traceback: String,
    pub instructions: u64,
    pub limit: u64,
}

impl Overrun {
    fn message(&self) -> String {
        format!(
            "{} ran over its instruction budget of {} (wm.instruction_budget) and was stopped\n{}",
            self.source, self.limit, self.traceback
        )
    }

    fn into_lua_table(&self, lua: &Lua) -> mlua::Result<mlua::Value> {
        let info = lua.create_table()?;
        info.set("source", self.source.as_str())?;
        info.set("traceback", self.traceback.as_str())?;
        info.set("instructions", self.instructions)?;
        info.into_lua(lua)
    }
}

pub struct InstructionBudget {
    limit: Cell<u64>,
    used: Cell<u64>,
    entries_running: Cell<u32>,
    exceeded_at: RefCell<Option<String>>,
    overrun_listeners: LuaEventHandler,
}

impl InstructionBudget {
    pub fn install(lua: &Lua, overrun_listeners: LuaEventHandler) -> mlua::Result<Rc<Self>> {
        let budget = Rc::new(Self {
            limit: Cell::new(DEFAULT_INSTRUCTION_BUDGET),
            used: Cell::new(0),
            entries_running: Cell::new(0),
            exceeded_at: RefCell::new(None),
            overrun_listeners,
        });
        let counted = budget.clone();
        lua.set_global_hook(HookTriggers::new().every_nth_instruction(INSTRUCTIONS_PER_CHECK), move |lua, _| counted.count(lua))?;
        lua.set_app_data(budget.clone());
        Ok(budget)
    }

    pub fn limit(&self) -> u64 {
        self.limit.get()
    }

    pub fn set_limit(&self, limit: u64) -> Result<(), String> {
        if limit < MINIMUM_INSTRUCTION_BUDGET {
            return Err(format!("instruction_budget must be at least {MINIMUM_INSTRUCTION_BUDGET}, got {limit}"));
        }
        self.limit.set(limit);
        Ok(())
    }

    fn count(&self, lua: &Lua) -> mlua::Result<VmState> {
        if self.entries_running.get() == 0 {
            return Ok(VmState::Continue);
        }
        let used = self.used.get() + u64::from(INSTRUCTIONS_PER_CHECK);
        self.used.set(used);
        if used <= self.limit.get() {
            return Ok(VmState::Continue);
        }
        if self.exceeded_at.borrow().is_none() {
            let traceback = lua.traceback(None, 0).map(|traceback| traceback.to_string_lossy()).unwrap_or_default();
            *self.exceeded_at.borrow_mut() = Some(traceback);
        }
        resume_unwind(Box::new(BudgetExceeded))
    }

    fn run_outermost<T>(&self, lua: &Lua, source: &str, call: impl FnOnce() -> mlua::Result<T>) -> mlua::Result<T> {
        self.used.set(0);
        self.exceeded_at.borrow_mut().take();
        self.entries_running.set(1);
        let result = catch_unwind(AssertUnwindSafe(call));
        self.entries_running.set(0);
        let traceback = self.exceeded_at.borrow_mut().take();
        match result {
            Ok(result) if traceback.is_none() => return result,
            Ok(_) => {}
            Err(payload) if payload.is::<BudgetExceeded>() => {}
            Err(payload) => return Err(mlua::Error::external(format!("{source} panicked: {}", panic_message(payload.as_ref())))),
        }
        let overrun = Overrun { source: source.to_owned(), traceback: traceback.unwrap_or_default(), instructions: self.used.get(), limit: self.limit.get() };
        if source != OVERRUN_EVENT {
            if let Ok(info) = overrun.into_lua_table(lua) {
                let _ = self.overrun_listeners.emit_with(lua, OVERRUN_EVENT.to_owned(), info);
            }
        }
        Err(mlua::Error::external(overrun.message()))
    }
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("panic without a message")
}

pub fn run_lua_entry<T>(lua: &Lua, source: &str, call: impl FnOnce() -> mlua::Result<T>) -> mlua::Result<T> {
    let budget = lua.app_data_ref::<Rc<InstructionBudget>>().map(|budget| budget.clone());
    match budget {
        Some(budget) if budget.entries_running.get() == 0 => budget.run_outermost(lua, source, call),
        _ => call(),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use mlua::{Function, LuaOptions, StdLib};

    use super::*;

    fn budgeted_lua() -> (Lua, Rc<InstructionBudget>, LuaEventHandler) {
        let lua = Lua::new_with(StdLib::ALL_SAFE, LuaOptions::new().catch_rust_panics(false)).unwrap();
        let listeners = LuaEventHandler::new();
        let budget = InstructionBudget::install(&lua, listeners.clone()).unwrap();
        lua.load("overruns = {}").exec().unwrap();
        let record: Function = lua.load("return function(info) table.insert(overruns, info.source .. ' ' .. info.instructions) end").eval().unwrap();
        listeners.add_function(&lua, OVERRUN_EVENT.into(), record).unwrap();
        (lua, budget, listeners)
    }

    fn run(lua: &Lua, source: &str, code: &str) -> mlua::Result<mlua::Value> {
        let function: Function = lua.load(code).into_function().unwrap();
        run_lua_entry(lua, source, || function.call(()))
    }

    fn overruns(lua: &Lua) -> Vec<String> {
        lua.load("return overruns").eval().unwrap()
    }

    #[test]
    fn a_loop_that_never_ends_is_stopped_and_the_next_call_runs() {
        let (lua, budget, _) = budgeted_lua();
        let started = Instant::now();
        let error = run(&lua, "timer", "while true do end").unwrap_err().to_string();
        assert!(started.elapsed().as_millis() < 1000, "{:?}", started.elapsed());
        assert!(error.contains("timer ran over its instruction budget of 500000"), "{error}");
        assert!(error.contains("stack traceback:\n\t") && error.contains(":1: in main chunk"), "{error}");
        assert_eq!(overruns(&lua), ["timer 501000"]);
        assert_eq!(run(&lua, "timer", "return 1 + 1").unwrap(), mlua::Value::Integer(2));
        assert_eq!(budget.used.get() < 10_000, true);
    }

    #[test]
    fn pcall_and_coroutines_cannot_keep_a_runaway_going() {
        let (lua, _, _) = budgeted_lua();
        for code in [
            "while true do pcall(function() while true do end end) end",
            "while true do xpcall(function() for i = 1, 1e9 do end end, function(e) return e end) end",
            "while true do coroutine.resume(coroutine.create(function() while true do end end)) end",
            "while true do pcall(coroutine.wrap(function() while true do end end)) end",
        ] {
            assert!(run(&lua, "socket", code).is_err(), "{code}");
        }
        assert_eq!(overruns(&lua).len(), 4);
    }

    #[test]
    fn a_runaway_overrun_handler_does_not_fire_overrun_again() {
        let (lua, _, listeners) = budgeted_lua();
        let runaway: Function = lua.load("return function() while true do end end").eval().unwrap();
        listeners.add_function(&lua, OVERRUN_EVENT.into(), runaway).unwrap();
        assert!(run(&lua, "config", "while true do end").is_err());
        assert_eq!(overruns(&lua), ["config 501000"]);
    }

    #[test]
    fn a_nested_entry_shares_the_outer_budget() {
        let (lua, _, _) = budgeted_lua();
        let inner = lua
            .create_function(|lua, ()| run_lua_entry(lua, "inner", || lua.load("for i = 1, 400000 do end").exec()))
            .unwrap();
        lua.globals().set("inner", inner).unwrap();
        assert!(run(&lua, "outer", "inner() inner() inner()").is_err());
        assert_eq!(overruns(&lua).len(), 1);
        assert!(overruns(&lua)[0].starts_with("outer "), "{:?}", overruns(&lua));
    }

    #[test]
    fn a_rust_panic_under_pcall_stops_the_entry_and_the_next_call_runs() {
        let (lua, budget, _) = budgeted_lua();
        let explode = lua.create_function(|_, ()| -> mlua::Result<()> { panic!("broken invariant") }).unwrap();
        lua.globals().set("explode", explode).unwrap();
        let error = run(&lua, "focus", "after_pcall = false pcall(explode) after_pcall = true").unwrap_err().to_string();
        assert!(error.contains("focus panicked: broken invariant"), "{error}");
        assert_eq!(lua.globals().get::<bool>("after_pcall").unwrap(), false);
        assert_eq!(budget.entries_running.get(), 0);
        assert_eq!(run(&lua, "focus", "return 1 + 1").unwrap(), mlua::Value::Integer(2));
        assert!(overruns(&lua).is_empty());
    }

    #[test]
    fn a_handler_that_panics_does_not_stop_the_next_handler() {
        let (lua, _, listeners) = budgeted_lua();
        let explode = lua.create_function(|_, ()| -> mlua::Result<()> { panic!("broken invariant") }).unwrap();
        lua.globals().set("explode", explode).unwrap();
        lua.load("handled = {}").exec().unwrap();
        for code in ["return function() pcall(explode) table.insert(handled, 'first') end", "return function() table.insert(handled, 'second') end"] {
            listeners.add_function(&lua, "focus".into(), lua.load(code).eval().unwrap()).unwrap();
        }
        listeners.emit_with(&lua, "focus".into(), ()).unwrap();
        assert_eq!(lua.load("return handled").eval::<Vec<String>>().unwrap(), ["second"]);
    }

    #[test]
    fn the_budget_has_a_floor() {
        let (_, budget, _) = budgeted_lua();
        assert!(budget.set_limit(10).is_err());
        budget.set_limit(5000).unwrap();
        assert_eq!(budget.limit(), 5000);
    }

    #[test]
    fn a_normal_handler_is_far_below_the_default() {
        let (lua, budget, _) = budgeted_lua();
        let code = "local t = {} for i = 1, 2000 do t[#t + 1] = { x = i, y = i * 2, name = 'w' .. i } end table.sort(t, function(a, b) return a.y > b.y end) return #t";
        assert_eq!(run(&lua, "tick", code).unwrap(), mlua::Value::Integer(2000));
        assert!(budget.used.get() * 2 < DEFAULT_INSTRUCTION_BUDGET, "{}", budget.used.get());
    }
}
