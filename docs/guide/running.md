# Running Hazel

Build it with `cargo build` and run `target/debug/hazel`. Where it runs decides how:

- **From a tty**, with no `WAYLAND_DISPLAY` set, Hazel takes the session through libseat and drives the monitors and input devices itself.
- **Inside another Wayland session** it opens a window there and runs nested in it. That's the way to try a config without leaving your desktop. [`wm.outputs:add_virtual`](/reference/OutputList#add_virtual) adds more outputs, but only when nested.

Hazel then loads `main.lua` from [the config directory](./config). Apps find Hazel through `WAYLAND_DISPLAY`, which it sets for every process it starts.

## The session environment

On a tty, once it is ready for apps, Hazel pushes `WAYLAND_DISPLAY`, `XDG_CURRENT_DESKTOP` and `XDG_SESSION_TYPE=wayland` to `systemctl --user` and to dbus activation. Services started by systemd or dbus, such as portals and notification daemons, can then reach it. `XDG_CURRENT_DESKTOP` is `hazel` unless it was already set when Hazel started.

On quit Hazel unsets them in systemd and empties them in dbus, which has no way to unset a variable. A failure is logged and Hazel carries on.

Nested, Hazel pushes nothing. For other variables, such as `DISPLAY` below, use [`wm:import_environment`](/reference/Wm#import_environment).

## X applications

Hazel has no X support of its own. Start `xwayland-satellite` from Lua with [`Process.spawn`](/reference/Process#spawn). X programs reach Hazel through it. It prints the display it listens on. Read that in `on_stdout` or `on_stderr`, then pass it on with `wm:import_environment({ DISPLAY = ... })` and in the `env` of later spawns.

## Talking to a running Hazel

`hazel eval '<lua>'` runs a chunk of Lua in the running config and prints what it returns. `hazel repl` is a prompt for the same. Both find Hazel through `WAYLAND_DISPLAY`, so run them in a terminal inside Hazel. See [Socket](/reference/socket).
