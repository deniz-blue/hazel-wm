# hazel-wm

will it work?

A Wayland compositor built on smithay and configured in Lua.

Documentation: [hazel.deniz.blue](https://hazel.deniz.blue), built from [docs/](docs/). Start with [Installation](docs/guide/installation.md) and the [Lua API reference](docs/reference/index.md).

To build the docs: `cd docs && pnpm install && pnpm docs:build`.

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

## Where things are

Under `src/`:

- `animation/`: animated values, springs, tweens, easing
- `backend/`: the tty and nested backends
- `capture/`: screenshots, screencopy, image copy capture
- `clipboard/`: selections and data control
- `compositor/`: the `Hazel` struct and its state, protocol globals, the end of each event loop turn, the headless session tests run against
- `drawing/`: drawables, text, images
- `geometry/`: `Point`, `Size`, `Rect`, insets
- `input/`: devices, seats, virtual keyboards and pointers
- `ipc/`: the socket `hazel eval`, `repl`, `reload`, `errors` and `quit` talk over
- `keyboard/`: keys, focus, layouts and repeat, lock keys, shortcut inhibiting, input methods
- `layers/`: layer shell surfaces
- `lua/`: the runtime, `wm`, reload, errors, events, timers, the instruction budget, `types.lua`
- `output/`: outputs, areas and views, EDID, virtual outputs, output management, power and gamma
- `pointer/`: motion, buttons, scroll, gestures, grabs, constraints, absolute mapping, drag and drop, the cursor
- `processes/`: spawning and watching processes
- `render/`: what an output draws each frame, blur, corner cutouts, the backdrop
- `session/`: session lock, idle, the environment published at session start
- `stall_log/`: warnings when something takes too long
- `surface/`: client surfaces, commits, buffers, scale, presentation
- `touch/`: touchscreens, which screen each one is, and drags made by finger
- `window/`: windows and popups, xdg shell, decorations, activation, foreign toplevels
- `cli.rs`: the command line
- `fd_transfer.rs`: reading and writing file descriptors on the event loop
- `locking.rs`: taking a poisoned mutex anyway

A thing's Lua API is its `lua.rs` or `lua/`, and its tests through Lua are `lua_tests.rs` or `lua_tests/`.
