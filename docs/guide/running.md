# Running Hazel

Build it with `cargo build` and run `target/debug/hazel`. Where it runs decides how:

- **From a tty**, with no `WAYLAND_DISPLAY` set, Hazel takes the session through libseat and drives the monitors and input devices itself.
- **Inside another Wayland session** it opens a window there and runs nested in it. This is the way to try a config without leaving your desktop. `wm.outputs:add_virtual` adds more outputs under the nested backend.

Hazel then loads `main.lua` from [the config directory](./config). Clients find it through `WAYLAND_DISPLAY`, which Hazel sets for every process it starts.

## The session environment

On a tty, once its socket is up, Hazel pushes `WAYLAND_DISPLAY`, `XDG_CURRENT_DESKTOP` and `XDG_SESSION_TYPE=wayland` to `systemctl --user` and to dbus activation, so services started by systemd or dbus (portals, notification daemons) can reach it. `XDG_CURRENT_DESKTOP` is `hazel` unless it was already set when Hazel started. On quit it unsets them in systemd and empties them in dbus, which has no way to unset a variable. A failure is logged and Hazel carries on.

Nested, Hazel pushes nothing: the outer session's environment belongs to that session. For other variables, such as `DISPLAY` below, use [`wm:import_environment`](/reference/Wm).

## X applications

Hazel has no X code. Start `xwayland-satellite` from Lua with `Process.spawn` and X programs reach it as ordinary Wayland clients. It prints the display it listens on; read that in `on_stdout` or `on_stderr`, then pass it on with `wm:import_environment({ DISPLAY = ... })` and in the `env` of later spawns.

## Talking to a running Hazel

`hazel eval '<lua>'` runs a chunk of Lua in the running config and prints what it returns, and `hazel repl` is a prompt for the same. See [Socket](/reference/socket).
