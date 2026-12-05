# Debugging

## The log

Hazel logs to standard error.

- Nested, that's the terminal you started it from.
- Started with `hazel session`, from a display manager or a tty, it's `~/.local/state/hazel/hazel.log`. The session before is in `hazel.log.old`. It has only warnings and errors unless `RUST_LOG` is set.

`print` in the config writes to the log, not to a terminal:

```lua
print("windows open:", #wm.windows)
```

```text
INFO hazel::lua::runtime: print(): windows open:	2
```

A `stall:` warning means something took, or was handled late by, more than 100 ms: `took` names what was running (a pause that hit in the middle of it counts too), and `handled ... late` with no slow work around it means Hazel wasn't running (swap, a busy CPU), unless it's a vblank handled soon after the kernel stamped it, where the screen flip itself came late.

To see only the config's own lines and errors, start Hazel with `RUST_LOG`:

```sh
RUST_LOG=warn,hazel::lua::runtime=info hazel run
```

## When the config has an error

A config that fails to load on save leaves the one that was running. At start, Hazel runs with no config until you save a fixed one.

Hazel shows the error in a red box in the top-left corner of every output, such as `main.lua:12: attempt to call a nil value (global 'bnid')`. Only the first line is shown. The log has all of it, with the traceback:

```text
ERROR hazel::lua::reload: Error loading Lua, keeping the current one: runtime error: /home/you/.config/hazel/main.lua:12: attempt to call a nil value (global 'bnid')
```

Fix it and save again. The box goes away once a config loads.

An error inside a handler, such as a key binding that calls something wrong, is logged each time the handler runs. The other handlers keep working. The same goes for timers, process callbacks and clipboard reads.

- The error shows in a second box under the load error, for 10 seconds.
- A newer error replaces it.
- The same error again counts up instead, as `x3`, and keeps the box up another 10 seconds.

A load error that comes back the same on the next save counts up the same way.

The boxes are drawn over everything, the lock screen too, so they show even when the config is too broken to draw anything.

`hazel errors` prints the same errors in full, with their tracebacks, and when the config last loaded. It exits with 1 while there are errors, so a script can save the config and then check it:

```sh
hazel errors || echo "the config has errors"
```

See [`hazel errors`](/reference/socket#errors).

## `hazel eval` and `hazel repl`

`hazel eval` runs Lua inside the running config and prints what it returns. Run it in a terminal inside Hazel:

```sh
hazel eval '#wm.windows'
hazel eval 'return wm.windows:map(function(window) return window.app_id end)'
```

It sees the same `wm` the config does, so it is the quickest way to find an app id for a window rule, an output's name, or what's in `wm.data`:

```sh
hazel eval 'wm.data'
```

`hazel repl` is a prompt for the same, one chunk per line. A line that leaves a block open, like `for i = 1, 3 do`, waits for the rest.

- Locals don't carry over between chunks. Globals do, until the next reload.
- `print` still goes to the log. Return values instead.
- Exit code 0 when the chunk ran, 1 on a Lua error, 2 when Hazel can't be reached.

Every command: [Socket](/reference/socket).

## A handler that never ends

A loop that never finishes would freeze the whole desktop. Hazel stops any call into the config after 500000 Lua instructions and logs where it was:

```text
ERROR hazel::lua::event_handler: Error details: key ran over its instruction budget of 500000 (wm.instruction_budget) and was stopped
```

The handler stays registered and runs again next time. If something heavy really needs more, raise the limit at the top of `main.lua`:

```lua
wm.instruction_budget = 2000000
```

See [Instruction budget](/reference/instruction-budget).

## Screenshots

[`wm:screenshot`](/reference/Wm#screenshot) writes a PNG of an output, which helps when you ask someone about a layout:

```sh
hazel eval 'wm:screenshot("/tmp/hazel.png")'
```

`grim` works too, nested and on a tty.
