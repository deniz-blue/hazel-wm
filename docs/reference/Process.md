# Class `Process`

Starting programs and signalling them. `Process.spawn` returns the new process's pid, and `Process.kill` signals it.

The default bindings in `test/keys.lua` start a terminal this way. To read a program's output, pass callbacks:

```lua
Process.spawn("sh", { "-c", "date +%H:%M" }, {
	on_stdout = function(line) print("the time is", line) end,
	on_exit = function(report) print("date exited with", report.status) end,
})
```

## Functions

### `Process.spawn(program: string, args: string[]?, options: ProcessOptions?) -> integer` {#spawn}

Starts `program` with `args` and returns its pid without waiting for it. A program name without a slash is looked up in `PATH`. The arguments go to the program as they are, with no shell; for a shell command line, start `sh` with `{ "-c", line }`.

A program that cannot be started, for example one that does not exist, raises an error.

The process inherits Hazel's environment, including `WAYLAND_DISPLAY`, plus `options.env`. Its standard input is empty. Its output is thrown away unless `on_stdout` or `on_stderr` is set. It runs in a process group of its own, so `Process.kill` and `timeout` reach the programs it starts too.

At a reload, a process with any `on_*` callback gets SIGTERM unless `survives_reload` is set. A process started without callbacks keeps running. When Hazel quits, every process it started gets SIGTERM, and SIGKILL half a second later if it is still running.

```lua
if not wm.is_reload then
	Process.spawn("sh", { "-c", "echo session started >> /tmp/hazel-session.log" })
end
```

### `Process.kill(pid: integer, signal: "term" | "kill" | "int" | "hup"?) -> boolean` {#kill}

Sends `signal`, `"term"` by default, to the process group of a process started with `Process.spawn`. True when the process was still running, false when it has exited or Hazel did not start it. Any other signal name raises an error.

```lua
local sleeper = Process.spawn("sleep", { "60" })
Timer.after(1000, function() Process.kill(sleeper, "int") end)
```

## Options

### `options.env: table<string, string>?` {#env}

Variables added to the environment the process inherits, replacing ones with the same name.

### `options.cwd: string?` {#cwd}

The directory the process starts in. Without it, Hazel's own working directory.

### `options.timeout: number?` {#timeout}

Milliseconds the process may run. Then its process group gets SIGTERM, and SIGKILL a second later if it is still running; the exit report has `timed_out = true`. A negative timeout is ignored.

```lua
Process.spawn("sleep", { "30" }, {
	timeout = 2000,
	on_exit = function(report) print("timed out:", report.timed_out) end,
})
```

### `options.on_stdout: fun(line: string)?` {#on_stdout}

Called once for each line the process writes to standard output, without the line ending (`\n` or `\r\n`). A last line with no line ending arrives when the process exits. Each call has its own [instruction budget](./instruction-budget), and an error in it is logged.

### `options.on_stderr: fun(line: string)?` {#on_stderr}

The same for standard error.

### `options.on_exit: fun(report: ExitReport)?` {#on_exit}

Called once when the process has exited, after the last output lines.

### `options.survives_reload: boolean?` {#survives_reload}

Keeps a process that has callbacks running through a reload. Its callbacks are dropped either way, since the config that set them is gone.

## Exit report

### `report.status: integer?` {#status}

The exit code, or nil when the process was killed by a signal.

### `report.signal: integer?` {#signal}

The number of the signal that killed it, such as 15 for SIGTERM, or nil when it exited by itself.

### `report.timed_out: boolean` {#timed_out}

True when `timeout` ran out and Hazel signalled it.
