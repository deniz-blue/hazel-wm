pub mod observers;

use std::{ffi::OsStr, os::unix::ffi::OsStrExt, path::PathBuf, process::Command, rc::Rc, time::Duration};

use mlua::{FromLua, Function, Lua, Table, UserData, UserDataFields, UserDataMethods, Value};
use rustix::process::Signal;

use crate::{
    compositor::GlobalHazel,
    lua::{
        object_data::{DataOwner, add_data_field},
        typedefs::{
            TableShape,
            typed_registration::{GlobalClass, TypedFields, TypedMethods},
        },
        userdata::{
            metamethods::{add_equality_by_value, add_text_metamethods},
            unknown_fields::add_unknown_field_errors,
        },
    },
    processes::{
        OnReload, Watch,
        lua::observers::{ProcessCallbacks, ProcessObservers},
    },
};

pub const EXIT_REPORT: TableShape = TableShape {
    name: "ExitReport",
    description: None,
    fields: &[
        "status: integer? # exit code, nil when the process was killed by a signal",
        "signal: integer? # the signal that killed the process",
        "timed_out: boolean",
    ],
};

pub const PROCESS_OPTIONS: TableShape = TableShape {
    name: "ProcessOptions",
    description: None,
    fields: &[
        "env: table<string, string|false>? # false removes the variable",
        "cwd: string?",
        "timeout: number? # milliseconds before the process gets SIGTERM, and SIGKILL a second later",
        "on_stdout: fun(line: string)?",
        "on_stderr: fun(line: string)?",
        "on_exit: fun(report: ExitReport)?",
        "survives_reload: boolean? # keep the process running through a reload; its callbacks are dropped",
    ],
};

#[derive(Default)]
struct ProcessOptions {
    env: Vec<(Vec<u8>, Option<Vec<u8>>)>,
    cwd: Option<PathBuf>,
    timeout: Option<Duration>,
    on_stdout: Option<Function>,
    on_stderr: Option<Function>,
    on_exit: Option<Function>,
    survives_reload: bool,
}

impl FromLua for ProcessOptions {
    fn from_lua(value: Value, _: &Lua) -> mlua::Result<Self> {
        let table = match value {
            Value::Nil => return Ok(Self::default()),
            Value::Table(table) => table,
            other => {
                return Err(mlua::Error::FromLuaConversionError {
                    from: other.type_name(),
                    to: "ProcessOptions".to_owned(),
                    message: Some("expected a table of options".to_owned()),
                });
            }
        };
        let mut env = vec![];
        if let Some(vars) = table.get::<Option<Table>>("env")? {
            for pair in vars.pairs::<mlua::String, Value>() {
                let (name, value) = pair?;
                let value = match value {
                    Value::String(value) => Some(value.as_bytes().to_vec()),
                    Value::Boolean(false) => None,
                    other => {
                        return Err(mlua::Error::external(format!(
                            "env.{} must be a string, or false to remove it, not {}",
                            name.to_string_lossy(),
                            other.type_name()
                        )));
                    }
                };
                env.push((name.as_bytes().to_vec(), value));
            }
        }
        let cwd = table.get::<Option<mlua::String>>("cwd")?.map(|cwd| PathBuf::from(OsStr::from_bytes(&cwd.as_bytes())));
        let timeout = table
            .get::<Option<f64>>("timeout")?
            .filter(|ms| *ms >= 0.0)
            .map(|ms| Duration::try_from_secs_f64(ms / 1000.0).map_err(|_| mlua::Error::external("timeout is too large")))
            .transpose()?;
        Ok(Self {
            env,
            cwd,
            timeout,
            on_stdout: table.get("on_stdout")?,
            on_stderr: table.get("on_stderr")?,
            on_exit: table.get("on_exit")?,
            survives_reload: table.get::<Option<bool>>("survives_reload")?.unwrap_or_default(),
        })
    }
}

impl ProcessOptions {
    const fn watch(&self) -> Watch {
        Watch {
            stdout: self.on_stdout.is_some(),
            stderr: self.on_stderr.is_some(),
            exit: self.on_exit.is_some(),
            timeout: self.timeout,
            on_reload: if self.survives_reload { OnReload::KeepRunning } else { OnReload::Terminate },
        }
    }

    fn callbacks(&self, lua: &Lua) -> mlua::Result<ProcessCallbacks> {
        let key = |callback: &Option<Function>| callback.clone().map(|f| lua.create_registry_value(f)).transpose();
        Ok(ProcessCallbacks { on_stdout: key(&self.on_stdout)?, on_stderr: key(&self.on_stderr)?, on_exit: key(&self.on_exit)? })
    }
}

fn command(program: &mlua::String, args: &[mlua::String], options: &ProcessOptions) -> Command {
    let mut command = Command::new(OsStr::from_bytes(&program.as_bytes()));
    command.args(args.iter().map(|arg| OsStr::from_bytes(&arg.as_bytes()).to_owned()));
    for (name, value) in &options.env {
        match value {
            Some(value) => command.env(OsStr::from_bytes(name), OsStr::from_bytes(value)),
            None => command.env_remove(OsStr::from_bytes(name)),
        };
    }
    if let Some(cwd) = &options.cwd {
        command.current_dir(cwd);
    }
    command
}

#[derive(PartialEq, Eq)]
pub struct LuaProcess {
    pub pid: u32,
}

impl UserData for LuaProcess {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("pid: integer", |_, this| Ok(this.pid));
        add_data_field(fields, "data: table # kept through reloads if the process is; nil once it has exited", |this: &Self| DataOwner::Process(this.pid));
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Process");
        methods.add_typed_method(
            "kill(signal: (\"term\"|\"kill\"|\"int\"|\"hup\")?): boolean running # Signals the process; false once it has exited.",
            |_, this, signal: Option<String>| kill(this.pid, signal.as_deref()),
        );
        add_text_metamethods(methods, |_, this| Ok(format!("Process {}", this.pid)));
        add_equality_by_value(methods);
    }
}

const SHELL: &str = "/bin/sh";

fn start(lua: &Lua, processes: &ProcessObservers, program: &mlua::String, args: &[mlua::String], options: &ProcessOptions) -> mlua::Result<LuaProcess> {
    let command = command(program, args, options);
    let callbacks = options.callbacks(lua)?;
    GlobalHazel::try_with(|hazel| {
        let pid = hazel
            .processes
            .spawn(command, options.watch())
            .map_err(|error| mlua::Error::external(format!("can't start {}: {error}", program.to_string_lossy())))?;
        processes.register(pid, callbacks);
        Ok(LuaProcess { pid })
    })
}

pub fn register(lua: &Lua, processes: Rc<ProcessObservers>) -> mlua::Result<()> {
    let process = GlobalClass::new(lua, "Process")?;
    let spawn_processes = processes.clone();
    process.add_function(
        "spawn(program: string, args: string[]?, options: ProcessOptions?): Process # Starts a process without waiting for it. Processes with an on_* callback are stopped on reload unless survives_reload is set.",
        move |lua, (program, args, options): (mlua::String, Option<Vec<mlua::String>>, ProcessOptions)| {
            start(lua, &spawn_processes, &program, &args.unwrap_or_default(), &options)
        },
    )?;
    process.add_function(
        "shell(command: string, options: ProcessOptions?): Process # Runs `command` with /bin/sh -c; otherwise the same as spawn.",
        move |lua, (shell_command, options): (mlua::String, ProcessOptions)| {
            let args = [lua.create_string("-c")?, shell_command];
            start(lua, &processes, &lua.create_string(SHELL)?, &args, &options)
        },
    )?;
    process.install()
}

fn kill(pid: u32, signal: Option<&str>) -> mlua::Result<bool> {
    let signal = match signal {
        None | Some("term") => Signal::TERM,
        Some("kill") => Signal::KILL,
        Some("int") => Signal::INT,
        Some("hup") => Signal::HUP,
        Some(other) => return Err(mlua::Error::external(format!("unknown signal {other:?}, expected term, kill, int or hup"))),
    };
    GlobalHazel::try_with(|hazel| Ok(hazel.processes.signal(pid, signal)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::processes::{Completed, run_to_completion};

    fn run(lua: &Lua, program: &str, args: &[&str], options: &str) -> Completed {
        let program = lua.create_string(program).unwrap();
        let args: Vec<mlua::String> = args.iter().map(|arg| lua.create_string(arg).unwrap()).collect();
        let options: ProcessOptions = lua.load(options).eval().unwrap();
        run_to_completion(command(&program, &args, &options), options.timeout).unwrap()
    }

    #[test]
    fn a_command_keeps_bytes_that_are_not_utf8() {
        let lua = Lua::new();
        let completed = run(&lua, "printf", &["\\303\\251\\377"], "return nil");
        assert_eq!(completed.stdout, [0xc3, 0xa9, 0xff]);
    }

    #[test]
    fn a_command_gets_the_env_and_cwd_from_its_options() {
        let lua = Lua::new();
        let completed = run(&lua, "sh", &["-c", "echo $GREETING; pwd"], r#"return { env = { GREETING = "hi" }, cwd = "/tmp" }"#);
        assert_eq!(completed.stdout, b"hi\n/tmp\n");
    }

    #[test]
    fn false_in_env_removes_an_inherited_variable() {
        let lua = Lua::new();
        let completed = run(&lua, "sh", &["-c", "echo ${HOME-removed}"], "return { env = { HOME = false } }");
        assert_eq!(completed.stdout, b"removed\n");
    }

    #[test]
    fn an_env_value_that_is_not_a_string_or_false_is_an_error() {
        let lua = Lua::new();
        let error = lua.load("return { env = { DEPTH = 3 } }").eval::<ProcessOptions>().err().unwrap().to_string();
        assert!(error.contains("env.DEPTH must be a string, or false to remove it, not integer"), "{error}");
    }

    #[test]
    fn a_completed_command_reports_its_exit_status() {
        let lua = Lua::new();
        assert_eq!(run(&lua, "sh", &["-c", "exit 3"], "return nil").report.code, Some(3));
    }

    #[test]
    fn a_command_that_outlives_its_timeout_is_stopped() {
        let lua = Lua::new();
        let report = run(&lua, "sleep", &["30"], "return { timeout = 50 }").report;
        assert_eq!((report.timed_out, report.code, report.signal), (true, None, Some(15)));
    }

    #[test]
    fn a_timeout_that_cannot_be_a_duration_is_an_error() {
        let lua = Lua::new();
        let options = |code: &str| lua.load(code).eval::<ProcessOptions>();
        assert!(options("return { timeout = math.huge }").is_err());
        assert!(options("return { timeout = 1e300 }").is_err());
        assert!(options("return { timeout = 0/0 }").is_ok());
        assert!(options("return { timeout = 1500 }").is_ok());
    }
}
