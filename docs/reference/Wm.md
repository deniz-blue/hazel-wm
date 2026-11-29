# Wm

- `wm.name: string`
- `wm.input: Input`
- `wm.session_lock: SessionLock`
- `wm.windows: WindowList`
- `wm.layers: LayerList`
- `wm.outputs: OutputList`
- `wm.is_reload: boolean`
- `wm.wayland_display: string`
- `wm.is_session_locked: boolean`
- `wm.store: table`: survives reloads, holds booleans, numbers, strings, Points, Sizes, Rects and tables of those
- `wm.instruction_budget: integer`: how many Lua instructions one call from Hazel into Lua may run, default 500000, at least 1000. See [Instruction budget](./instruction-budget)
- `wm:screenshot(path: string, output: Output?, options: { cursor: boolean? }?) -> nil`: writes a PNG of `output`, or of the main output when it is left out. A virtual output can be shot too. The cursors are left out unless `cursor = true`
- `wm:import_environment(variables: table) -> string[]`: pushes variables to systemd and dbus, returns the errors. On a tty Hazel already pushes `WAYLAND_DISPLAY`, `XDG_CURRENT_DESKTOP` and `XDG_SESSION_TYPE` itself, see [the session environment](/guide/running#the-session-environment)
- `wm:reload() -> nil`
- `wm:quit() -> nil`

## Wm events

- `wm:on("ready", function() end)`
- `wm:on("unload", function() end)`
- `wm:on("session_locked", function() end)`
- `wm:on("session_unlocked", function() end)`
- `wm:on("tick", function() end)`
- `wm:on("overrun", function(info: OverrunInfo) end)`: a call into Lua ran over `wm.instruction_budget` and was stopped. `info.source` is `"config"`, `"timer"`, `"socket"`, `"process"`, `"clipboard"` or the name of the event whose handler it was; `info.traceback` is where it was stopped; `info.instructions` is how many it ran, counted in steps of 1000
