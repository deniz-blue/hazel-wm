use std::{cell::RefCell, collections::HashMap, time::Instant};

use mlua::{Function, Lua, RegistryKey};

use crate::{
    core::{
        Hazel,
        stall_log::{self, Work},
    },
    lua::{callback_errors::report_callback_error, instruction_budget::run_lua_entry, object_data::DataOwner},
    processes::{ExitReport, LineBuffer, ProcessEvent, ProcessStream},
};

#[derive(Default)]
pub struct ProcessCallbacks {
    pub on_stdout: Option<RegistryKey>,
    pub on_stderr: Option<RegistryKey>,
    pub on_exit: Option<RegistryKey>,
}

impl ProcessCallbacks {
    const fn on_output(&self, stream: ProcessStream) -> Option<&RegistryKey> {
        match stream {
            ProcessStream::Stdout => self.on_stdout.as_ref(),
            ProcessStream::Stderr => self.on_stderr.as_ref(),
        }
    }
}

#[derive(Default)]
struct Observed {
    callbacks: ProcessCallbacks,
    stdout: LineBuffer,
    stderr: LineBuffer,
}

impl Observed {
    const fn lines_of(&mut self, stream: ProcessStream) -> &mut LineBuffer {
        match stream {
            ProcessStream::Stdout => &mut self.stdout,
            ProcessStream::Stderr => &mut self.stderr,
        }
    }
}

#[derive(Default)]
pub struct ProcessObservers {
    observed: RefCell<HashMap<u32, Observed>>,
}

impl ProcessObservers {
    pub fn register(&self, pid: u32, callbacks: ProcessCallbacks) {
        self.observed.borrow_mut().insert(pid, Observed { callbacks, ..Default::default() });
    }

    pub fn dispatch(&self, lua: &Lua, event: ProcessEvent) {
        match event {
            ProcessEvent::Output(pid, stream, chunk) => self.deliver_lines(lua, pid, &chunk, stream),
            ProcessEvent::Exited(pid, report) => self.deliver_exit(lua, pid, report),
        }
    }

    fn callback(&self, lua: &Lua, pid: u32, pick: impl Fn(&ProcessCallbacks) -> Option<&RegistryKey>) -> Option<Function> {
        let observed = self.observed.borrow();
        let key = pick(&observed.get(&pid)?.callbacks)?;
        lua.registry_value(key).ok()
    }

    fn deliver_lines(&self, lua: &Lua, pid: u32, chunk: &[u8], stream: ProcessStream) {
        let lines = {
            let mut observed = self.observed.borrow_mut();
            let Some(observed) = observed.get_mut(&pid) else { return };
            observed.lines_of(stream).push(chunk)
        };
        self.call_with_lines(lua, pid, stream, lines);
    }

    fn call_with_lines(&self, lua: &Lua, pid: u32, stream: ProcessStream, lines: Vec<Vec<u8>>) {
        let callback = self.callback(lua, pid, |callbacks| callbacks.on_output(stream));
        let Some(callback) = callback else { return };
        for line in lines {
            let Ok(line) = lua.create_string(&line) else { continue };
            if let Err(e) = stall_log::warn_if_slow(Work::LuaProcessCallback, || run_lua_entry(lua, "process", || callback.call::<()>(line))) {
                report_callback_error(lua, "Error in process output callback", &e);
            }
        }
    }

    fn deliver_exit(&self, lua: &Lua, pid: u32, report: ExitReport) {
        let rest = {
            let mut observed = self.observed.borrow_mut();
            let Some(observed) = observed.get_mut(&pid) else { return };
            (observed.stdout.finish(), observed.stderr.finish())
        };
        self.call_with_lines(lua, pid, ProcessStream::Stdout, rest.0.into_iter().collect());
        self.call_with_lines(lua, pid, ProcessStream::Stderr, rest.1.into_iter().collect());
        let callback = self.callback(lua, pid, |callbacks| callbacks.on_exit.as_ref());
        if let Some(callback) = callback {
            let result = exit_table(lua, report)
                .and_then(|table| stall_log::warn_if_slow(Work::LuaProcessCallback, || run_lua_entry(lua, "process", || callback.call::<()>(table))));
            if let Err(e) = result {
                report_callback_error(lua, "Error in process exit callback", &e);
            }
        }
        if let Some(observed) = self.observed.borrow_mut().remove(&pid) {
            for key in [observed.callbacks.on_stdout, observed.callbacks.on_stderr, observed.callbacks.on_exit].into_iter().flatten() {
                let _ = lua.remove_registry_value(key);
            }
        }
    }
}

fn exit_table(lua: &Lua, report: ExitReport) -> mlua::Result<mlua::Table> {
    let table = lua.create_table()?;
    table.set("status", report.code)?;
    table.set("signal", report.signal)?;
    table.set("timed_out", report.timed_out)?;
    Ok(table)
}

impl Hazel {
    pub fn deliver_process_events(&mut self) {
        let wm = self.wm();
        let events = self.processes.poll(Instant::now());
        let exited: Vec<DataOwner> = events.iter().filter_map(ProcessEvent::exited_pid).map(DataOwner::Process).collect();
        for owner in &exited {
            self.ensure_object_data(owner);
        }
        for event in events {
            wm.processes.dispatch(&self.lua.lua, event);
        }
        for owner in &exited {
            self.drop_object_data(owner);
        }
    }
}
