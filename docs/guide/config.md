# The config directory

Hazel's config is a directory with a `main.lua` in it. Hazel looks for it here:

1. `$HAZEL_COMPOSITOR_DIR`, when that is set.
2. Otherwise `$XDG_CONFIG_HOME/hazel`, or `~/.config/hazel` when `XDG_CONFIG_HOME` isn't set.

Without either, Hazel stops at start with an error naming the path it looked for:

```text
Hazel has no config: /home/you/.config/hazel/main.lua does not exist; create it, or set HAZEL_COMPOSITOR_DIR
```

`HAZEL_COMPOSITOR_DIR` is taken as it is. Without a `main.lua` there, Hazel logs an error and runs with no config until one is saved.

## Modules

The config directory comes first on `package.path`, as `<dir>/?.lua`. `require("layouts")` loads `layouts.lua` next to `main.lua`, and `require("layouts.dwindle")` loads `layouts/dwindle.lua`. A `layouts/init.lua` is not found this way.

Image drawables with a relative `path` load it from the config directory too.

## Reloading

Saving any file in the directory, or in a directory under it, reloads the config. So does [`wm:reload()`](/reference/Wm#reload).

The old config gets [`unload`](/reference/Wm#unload) first. The new one starts in a fresh Lua state with a new `wm`, and these carry over:

- windows, layers and outputs. The new config hears about each one through its usual event (`new_window`, `new_layer`, `added`), then gets [`ready`](/reference/Wm#ready).
- [`wm.store`](/reference/Wm#store).
- processes started without callbacks.

Everything else of the old config is gone: its listeners, timers and drawables. Processes it started with callbacks get SIGTERM, unless they were started with `survives_reload`.

A config that fails to load leaves the previous one running. If the first load at start fails, Hazel runs with no config. Saving a fixed file loads it.

## Where to go next

The [reference](/reference/) lists everything a config can use. A layout is mostly [`Rect`](/reference/Rect) arithmetic on an output's [`usable_area`](/reference/Output#usable_area), applied through [`window.box`](/reference/WindowBox). Key bindings are a [`key`](/reference/Input#key) handler.

Text drawables use the fonts installed on the system. See [Text](/reference/Text), [Font](/reference/Font) and [Drawable](/reference/Drawable).
