# hazel-wm

will it work?

- [Lua API](docs/lua-api.md)

## The config directory

Hazel runs `main.lua` from the first of these that applies:

1. `$HAZEL_COMPOSITOR_DIR`, when it is set
2. `$XDG_CONFIG_HOME/hazel` (`~/.config/hazel` when `XDG_CONFIG_HOME` is unset), when it has a `main.lua`
3. `./test`

`require` finds modules next to `main.lua`. Changing a file in the directory reloads the config.

## X applications

Hazel has no X code. Start `xwayland-satellite` from Lua with `Process.spawn` and X programs reach it as ordinary Wayland clients. It prints the display it listens on; read that in `on_stdout` or `on_stderr`, then pass it on with `wm:import_environment({ DISPLAY = ... })` and in the `env` of later spawns.

## Drawing from Lua

Lua can draw rectangles (with a corner radius and a border), text and PNG images on an output, on a window or across the desktop, and measure text before it lays it out. `test/windower.lua` puts title bars and buttons on floating windows and `test/map.lua` draws a map of every output on all of them; they are the examples.

Text is shaped and rasterized by `cosmic-text`, which finds the installed fonts through fontconfig's configuration files. See the `Text`, `Font` and `Drawable` sections of the [Lua API](docs/lua-api.md).

## Outputs and layouts

In `test/arrange.lua` every output has its own layout: dwindle or master (one module each in `test/layouts/`) or the floating windower, switched with super+space or `arrange.set_mode(output, name)`. On a switch or a reload the windows spring from where they are drawn to their new places. super+o opens `test/map.lua`, where outputs and windows are dragged around a map of the whole layout. `wm.outputs:add_virtual` makes an extra output under the nested backend, which is how the outputs code is tried without a second monitor.

## The scripts in test/

A config uses them with `require("desktop").setup({ arrange = { ... } })` after adding `test/?.lua` to `package.path`. `test/keys.lua` lists the key bindings. They are examples of the API, not a finished desktop.
