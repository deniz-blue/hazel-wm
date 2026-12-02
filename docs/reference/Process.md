# Class `Process`

A program Hazel started, made by [`Process.spawn`](#spawn) or [`Process.shell`](#shell). It can be signalled until it exits.

```lua
Process.shell("date +%H:%M", {
	on_stdout = function(line) print("the time is", line) end,
	on_exit = function(report) print("date exited with", report.status) end,
})
```

## Functions

### `Process.spawn(program: string, args: string[]?, options: ProcessOptions?) -> Process` {#spawn}

Starts `program` without waiting for it to exit.

- A name without a slash is looked up in `PATH`.
- There is no shell. For a command line, use [`Process.shell`](#shell).
- The process gets Hazel's environment, `WAYLAND_DISPLAY` included, plus [`options.env`](#env). Hazel adds `ELECTRON_OZONE_PLATFORM_HINT=auto` to its environment at start unless it was already set.
- Its standard input is empty. Its output is thrown away unless [`on_stdout`](#on_stdout) or [`on_stderr`](#on_stderr) is set.
- It gets a process group of its own, so [`process:kill`](#kill) and [`timeout`](#timeout) reach the programs it starts too.
- At a reload, a process with any `on_*` callback gets SIGTERM unless [`survives_reload`](#survives_reload) is set. One started without callbacks keeps running.
- When Hazel quits, every process it started gets SIGTERM, then SIGKILL half a second later if it's still running.

**Errors** when the program can't be started, for example when it doesn't exist.

```lua
if not wm.is_reload then
	Process.spawn("swaybg", { "-c", "#2e3440" })
end
```

### `Process.shell(command: string, options: ProcessOptions?) -> Process` {#shell}

Runs `command` with `/bin/sh -c`, for pipes, redirects, `$(...)` and `~`. Everything else is the same as [`Process.spawn`](#spawn): the options, the environment and the `Process` it returns.

- Always `/bin/sh`, never `$SHELL`, so a config behaves the same for everyone.
- A program in `command` that isn't installed doesn't raise an error. `sh` exits with status 127 and says so on standard error, which [`on_stderr`](#on_stderr) can read.

```lua
Process.shell("echo session started >> /tmp/hazel-session.log")
```

## Properties

### `process.pid: integer` <Badge type="info" text="read only" /> {#pid}

The process id.

- Two `Process` values for the same process are equal with `==`.

### `process.data: table` <Badge type="info" text="read only" /> {#data}

A table that belongs to this process. It [survives reloads](./Wm#data) as long as the process does: one that the reload stops reads as nil to the next config.

- It goes when the process exits. `on_exit` and the last output lines can still read it, and afterwards it reads nil.

## Methods

### `process:kill(signal: "term" | "kill" | "int" | "hup"?) -> boolean` {#kill}

Sends `signal` to the process's group.

- `signal` defaults to `"term"`.
- true when the process was still running. false once it has exited.

**Errors** for any other signal name.

```lua
local sleeper = Process.spawn("sleep", { "60" })
Timer.after(1000, function() sleeper:kill("int") end)
```

## Options

### `options.env: table<string, string | false>?` {#env}

Variables added to the environment the process gets. They replace ones with the same name.

- `false` removes the variable.

**Errors** for any other value.

```lua
Process.spawn("code", nil, { env = { ELECTRON_OZONE_PLATFORM_HINT = false } })
```

### `options.cwd: string?` {#cwd}

The directory the process starts in.

- nil: Hazel's own working directory.

### `options.timeout: number?` {#timeout}

Milliseconds the process may run. Then its process group gets SIGTERM, and SIGKILL a second later if it's still running.

- The exit report has [`timed_out`](#timed_out) set.
- A negative timeout is ignored.

**Errors** for an infinite or far too large timeout.

```lua
Process.spawn("sleep", { "30" }, {
	timeout = 2000,
	on_exit = function(report) print("timed out:", report.timed_out) end,
})
```

### `options.on_stdout: fun(line: string)?` {#on_stdout}

Called for each line the process writes to standard output, without the line ending (`\n` or `\r\n`).

- Each call has its own [instruction budget](./instruction-budget). An error in it is logged.
- A last line with no line ending arrives when the process exits.

### `options.on_stderr: fun(line: string)?` {#on_stderr}

The same for standard error.

### `options.on_exit: fun(report: ExitReport)?` {#on_exit}

Called once when the process has exited, after its last output lines.

### `options.survives_reload: boolean?` {#survives_reload}

Keeps a process with callbacks running through a reload.

- Its callbacks are dropped either way, with the config that set them.

## Exit report

### `report.status: integer?` {#status}

The exit code.

- nil when a signal killed the process.

### `report.signal: integer?` {#signal}

The number of the signal that killed the process, such as 15 for SIGTERM.

- nil when it exited by itself.

### `report.timed_out: boolean` {#timed_out}

Whether [`timeout`](#timeout) ran out and Hazel signalled the process.
