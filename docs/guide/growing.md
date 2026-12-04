# Growing a config

Once `main.lua` holds a few recipes it gets long. This page covers splitting it into files, what a reload keeps, and how parts of a config talk to each other.

## Where the config lives

The config is a directory with a `main.lua` in it. Hazel looks for it here:

1. `$HAZEL_COMPOSITOR_DIR`, when that is set.
2. Otherwise `$XDG_CONFIG_HOME/hazel`, or `~/.config/hazel` when `XDG_CONFIG_HOME` isn't set.
3. Without a `main.lua` there, the [setup screen](./first-config#from-the-setup-screen) Hazel installs: `hazel/main.lua` in `$XDG_DATA_HOME` (`~/.local/share`), then in each directory of `$XDG_DATA_DIRS` (`/usr/local/share:/usr/share`). The setup screen writes `main.lua` into the directory from step 2.

Without any of them, Hazel stops at start with an error naming the paths it looked in:

```text
Hazel has no config: /home/you/.config/hazel/main.lua does not exist, and no main.lua was installed in any of /home/you/.local/share/hazel, /usr/local/share/hazel, /usr/share/hazel; create it, or set HAZEL_COMPOSITOR_DIR
```

[`wm.compositor_dir`](/reference/Wm#compositor_dir) is the directory the running `main.lua` came from, and [`wm.config_dir`](/reference/Wm#config_dir) the one from step 1 or 2.

`HAZEL_COMPOSITOR_DIR` is taken as it is. Without a `main.lua` there, Hazel logs an error and runs with no config until one is saved.

## Modules

The config directory comes first on `package.path`, as `<dir>/?.lua`. `require("keys")` loads `keys.lua` next to `main.lua`, and `require("layouts.dwindle")` loads `layouts/dwindle.lua`. A `layouts/init.lua` is not found this way.

A module is a file that returns a table. This `keys.lua` holds the bindings from your first config:

```lua
local keys = {}
local bindings = {}

function keys.bind(modifiers, key, action)
	bindings[#bindings + 1] = { modifiers = modifiers, key = Key[key], action = action }
end

wm.input:on("key", function(event)
	if wm.is_session_locked or event.shortcuts_inhibited then return end
	for _, binding in ipairs(bindings) do
		if event.raw_key == binding.key and event.modifiers == binding.modifiers then
			event:prevent_default()
			if event.pressed then binding.action() end
			return
		end
	end
end)

return keys
```

and `main.lua` uses it:

```lua
local keys = require("keys")

keys.bind(Modifiers("super"), "Return", function() Process.spawn("foot") end)
keys.bind(Modifiers("super", "shift"), "r", function() wm:reload() end)
```

- `require` runs a file once per load and hands every caller the same table. Two modules that both `require("keys")` add to the same bindings.
- Every module sees the same globals: `wm`, `Key`, `Process` and the rest.
- Image drawables with a relative `path` load it from the config directory too.

For completion and type checking in your editor, Hazel writes its type definitions for [lua-language-server](https://luals.github.io) to `~/.local/share/hazel/types.lua` (under `$XDG_DATA_HOME` if that is set) every time it starts. A `.luarc.json` in the config directory points at that folder, and the setup screen writes one. `hazel typedefs` prints the same definitions. Don't keep a second copy in the config directory, or the language server sees everything twice.

```json
{
	"workspace.library": ["~/.local/share/hazel"]
}
```

## Reloading

Saving any file in the directory, or in a directory under it, reloads the config, except files and directories whose names start with a dot, such as `.git`. So does [`wm:reload()`](/reference/Wm#reload).

The old config gets [`unload`](/reference/Wm#unload) first. The new one starts in a fresh Lua state with a new `wm`, and these carry over:

- windows, layers and outputs. The new config hears about each one through its usual event (`new_window`, `new_layer`, `added`), then gets [`ready`](/reference/Wm#ready).
- [`wm.data`](/reference/DataOwner#data), and the `data` of each object that is still there.
- processes started without callbacks.

Everything else of the old config is gone: its listeners, timers, local variables, and every drawable that isn't kept in one of those `data` tables. Processes it started with callbacks get SIGTERM, unless they were started with `survives_reload`.

A config that fails to load leaves the previous one running. If the first load at start fails, Hazel runs with no config. Saving a fixed file loads it.

`wm.is_reload` is false for the first load and true after. Check it before starting programs that should run once per session.

## Keeping state with `data`

Locals start over on every reload. [`wm.data`](/reference/DataOwner#data) is a table that survives: the [Tiling](./recipes/layouts#tiling) recipe keeps its window order there, so saving the config doesn't reshuffle your windows.

```lua
wm.data.reloads = wm.data.reloads and wm.data.reloads + 1 or 0
print("reloads this session:", wm.data.reloads)
```

Windows, layers, outputs, seats, input devices and processes each have a `data` table of their own. It survives reloads too, and goes when the object does, so there is nothing to clean up when a window closes.

```lua
wm.windows:on("new_window", function(window)
	window.data.opened_at = window.data.opened_at or Timer.now()
end)
```

- Start from what's already there (`wm.data.x = wm.data.x or ...`), or each reload resets it.
- After a reload, `new_window` fires again for every open window. Don't count windows there.
- `first_content` fires again right after it for windows and layers that have drawn, so what you do there runs again too. A floating window from [your first config](./first-config) is centred again on every save.
- Data holds booleans, numbers, strings, Points, Sizes, Rects, those objects, and tables of them. [Drawables](/reference/Drawable#reloading) go in too, and stay on screen through the reload. A function, or a window or drawable used as a key, is left out, and the error box says so.
- A window kept in a list is still that window after a reload. One that has closed reads nil.

## Your own events

`wm:emit(name, ...)` fires an event that any part of the config can listen to with `wm:on(name, fn)`. It lets one module react to another without either `require`-ing the other.

```lua
wm:on("layout_changed", function(layout)
	print("layout is now", layout)
end)

wm:emit("layout_changed", "master")
```

The recipes use a few: `arrange` asks [Tiling](./recipes/layouts#tiling) to re-tile, `show_workspace` and `workspace_changed` belong to [Workspaces](./recipes/layouts#workspaces). Nothing happens when no one listens, so a recipe can emit `arrange` whether or not you use tiling.

- Handlers get the arguments, then `wm`.
- They run before `emit` returns, in the order they were added.
- One that raises an error is logged, and the rest still run.
