# Process

- `Process.spawn(program: string, args: string[]?, options: ProcessOptions?) -> integer`: starts the process without waiting for it and returns its pid. Processes with an `on_*` callback are stopped on reload unless `survives_reload` is set
- `Process.kill(pid: integer, signal: "term"|"kill"|"int"|"hup"?) -> boolean`: signals a process started with `Process.spawn`; false when there is no such process. `signal` defaults to `"term"`
- `ProcessOptions.env: table<string, string>?`
- `ProcessOptions.cwd: string?`
- `ProcessOptions.timeout: number?`: milliseconds before SIGTERM, SIGKILL a second later
- `ProcessOptions.on_stdout: fun(line: string)?`
- `ProcessOptions.on_stderr: fun(line: string)?`
- `ProcessOptions.on_exit: fun(report: ExitReport)?`
- `ProcessOptions.survives_reload: boolean?`: keep running through a reload, callbacks dropped
- `ExitReport.status: integer?`: nil when killed by a signal
- `ExitReport.signal: integer?`
- `ExitReport.timed_out: boolean`
