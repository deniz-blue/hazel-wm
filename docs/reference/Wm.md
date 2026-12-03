# Class `Wm`

The compositor, in the global `wm`. The lists, input, session lock, data and the config's own events all hang off it.

```lua
wm.data.launches = wm.data.launches or 0

wm.input:on("key", function(event)
	if event.state ~= "pressed" or not event.modifiers.super then return end
	if event.raw_key == Key.r and event.modifiers.shift then
		event:prevent_default()
		wm:reload()
	elseif event.raw_key == Key.t then
		event:prevent_default()
		wm.data.launches = wm.data.launches + 1
		Process.spawn("foot")
	end
end)

wm:on("ready", function()
	print("reloaded:", wm.is_reload, "terminals started:", wm.data.launches)
end)
```

## Properties

### `wm.name: string` <Badge type="info" text="read only" /> {#name}

Always `"Hazel"`.

### `wm.input: Input` <Badge type="info" text="read only" /> {#input}

Seats, keyboards, pointers, and the key, pointer and gesture events. See [`Input`](./Input).

### `wm.session_lock: SessionLock` <Badge type="info" text="read only" /> {#session_lock}

The lock screen. See [`SessionLock`](./SessionLock).

### `wm.windows: WindowList` <Badge type="info" text="read only" /> {#windows}

Every window, and the `new_window` event. See [`WindowList`](./WindowList).

### `wm.layers: LayerList` <Badge type="info" text="read only" /> {#layers}

Panels, docks, wallpapers and launchers. See [`LayerList`](./LayerList).

### `wm.outputs: OutputList` <Badge type="info" text="read only" /> {#outputs}

The monitors, or Hazel's own window when it runs nested. See [`OutputList`](./OutputList).

### `wm.drawables: DrawableList` {#drawables}

Drawables in global coordinates, the ones windows use. Each is drawn on every output it overlaps.

- Assigning a table replaces the whole list.
- A reload empties it, except for drawables kept in [data](#data).

```lua
wm.drawables = {
	DrawableRect({ left = 0, top = 0, width = 200, height = 4, color = "#4c7899", z = 10 }),
}
```

### `wm.backdrop_color: Color | string | Animated` {#backdrop_color}

What shows where nothing is drawn, on every output. Reads back as an [Animated](./Animated).

- Default: `#1a1a1a`.
- A reload keeps it.
- The lock screen has its own, [`wm.session_lock.backdrop_color`](./SessionLock#backdrop_color).

**Errors** for a string that isn't `#rrggbb` or `#rrggbbaa`.

```lua
wm.backdrop_color = Animated.tween("#2e3440", 300)
```

### `wm.blur_radius: number` {#blur_radius}

How far the blur reaches behind windows and layer surfaces that ask for one, in logical pixels. Apps ask through the ext-background-effect protocol, for a translucent terminal or panel for example. The blur covers only the part of the surface the app asks for and stops at the window's [`corner_radius`](./WindowBox#corner_radius).

- Default: 24.
- 0 to 192. 0 turns blur off.
- A reload keeps it.
- Popups and the lock screen aren't blurred.

**Errors** outside 0 to 192.

```lua
wm.blur_radius = 40
```

### `wm.is_reload: boolean` <Badge type="info" text="read only" /> {#is_reload}

False for the config Hazel loads at startup. True after `wm:reload()` or a change to a file in [`compositor_dir`](#compositor_dir).

Use it for things that should happen once per session, like starting a panel.

```lua
if not wm.is_reload then
	wm.data.session_started_ms = Timer.now()
end
```

### `wm.compositor_dir: string` <Badge type="info" text="read only" /> {#compositor_dir}

The directory the running `main.lua` was loaded from: [your config's](/guide/growing#where-the-config-lives), or the setup screen's when you have none.

### `wm.config_dir: string` <Badge type="info" text="read only" /> {#config_dir}

Where Hazel looks for your `main.lua`: `$HAZEL_COMPOSITOR_DIR` when it is set, otherwise `~/.config/hazel` (`$XDG_CONFIG_HOME/hazel`). The directory doesn't have to exist.

**Errors** when neither `HAZEL_COMPOSITOR_DIR` nor `HOME` is set.

```lua
print("my config goes in", wm.config_dir, "and this one came from", wm.compositor_dir)
```

### `wm.wayland_display: string` <Badge type="info" text="read only" /> {#wayland_display}

The socket name apps connect to, such as `"wayland-1"`. Processes Hazel starts get it as `WAYLAND_DISPLAY`.

### `wm.is_session_locked: boolean` <Badge type="info" text="read only" /> {#is_session_locked}

True from the moment a lock client asks to lock until it unlocks. That includes the short wait before every output shows the lock screen.

- Key handlers still run while it is true. A binding that shouldn't work on the lock screen checks it first.

### `wm.data: table` {#data}

A table that survives reloads. Keep state the next config needs here. What belongs to one window, output or other object goes in that object's own `data`: [`window.data`](./Window#data), [`output.data`](./Output#data), [`layer.data`](./Layer#data), [`seat.data`](./Seat#data), [`device.data`](./InputDevice#data) and [`process.data`](./Process#data).

All of these carry over the same way:

- They hold booleans, numbers, strings, Points, Sizes, Rects, windows, layers, outputs, seats, input devices, processes, [drawables](./Drawable), and tables of those up to 32 levels deep.
- The new config gets copies: equal values, not the same tables. A table reached twice comes back as two.
- A drawable isn't copied. The new config gets the same one, and it stays in the lists it was in, so it never leaves the screen. See [Reloading](./Drawable#reloading).
- A window or other object comes back as the same object, equal to any other handle to it with `==`. If it is gone by then, its entry reads nil, which leaves a hole in a list.
- An object can be a value but not a key, because two handles to it are two different keys.

::: warning
Anything else, such as a function, stops the reload, and so does an object or a drawable used as a key. The error is logged and the current config keeps running.
:::

```lua
wm.data.recent = wm.data.recent or {}

wm.windows:on("new_window", function(window)
	window.data.seen = (window.data.seen or 0) + 1
	window:on("focus", function(_, focused)
		if focused then wm.data.recent.window = window end
	end)
end)
```

### `wm.instruction_budget: integer` {#instruction_budget}

How many Lua instructions one call from Hazel into the config may run before it is stopped. See [Instruction budget](./instruction-budget).

- Default: 500000. Each load starts at the default again.

**Errors** for less than 1000.

## Methods

### `wm:screenshot(path: string, output: Output?, options: { cursor: boolean? }?) -> nil` {#screenshot}

Writes a PNG of `output`. Without `output`, the main output.

- The image is in physical pixels, so a scaled output gives a bigger image than its area.
- The cursor is left out unless `cursor = true`.
- It returns before the file exists. A file that can't be written is reported in the log.
- Only works nested. On a tty nothing is written.

**Errors** for any option other than `cursor`.

```lua
wm:screenshot("/tmp/hazel-output.png", output, { cursor = true })
```

### `wm:import_environment(variables: table) -> string[]` {#import_environment}

Sets environment variables in the systemd user manager and for D-Bus activation, for services started later. Returns the errors from the two, empty when both worked.

- It waits up to 2 seconds for each.
- On a tty, Hazel already sets `WAYLAND_DISPLAY`, `XDG_CURRENT_DESKTOP` and `XDG_SESSION_TYPE` this way. See [the session environment](/guide/recipes/session#what-systemd-and-d-bus-see).

**Errors** before setting anything when a key isn't a variable name: letters, digits and `_`, not starting with a digit.

```lua
local errors = wm:import_environment({ XDG_CURRENT_DESKTOP = "hazel" })
for _, problem in ipairs(errors) do print(problem) end
```

### `wm:reload() -> nil` {#reload}

Loads the config again once the current handler has returned. [`unload`](#unload) fires on the old config, the new one loads, then [`ready`](#ready) fires on it.

- If the new config fails to load, the error is logged and shown in the top-left corner until a load works, and the old one keeps running. Its `unload` handlers have already run. See [Debugging](/guide/debugging#when-the-config-has-an-error).

### `wm:quit() -> nil` {#quit}

Stops Hazel once the current handler has returned. `unload` does not fire.

- Processes started with `Process.spawn` or `Process.shell` get SIGTERM, then SIGKILL half a second later if they are still running.

```lua
wm.input:on("key", function(event)
	if event.raw_key == Key.Escape and event.modifiers.super and event.modifiers.shift then
		wm:quit()
	end
end)
```

### `wm:emit(name: string, ...: any) -> nil` {#emit}

Fires an event of the config's own. The handlers added with `wm:on(name, fn)` get the arguments, then `wm`.

- The handlers run before `emit` returns.
- One that raises is logged. The other handlers and the caller go on.

```lua
wm:on("layout_changed", function(layout)
	print("layout is now", layout)
end)

wm:emit("layout_changed", "master")
```

## Events

Listen with `wm:on(name, fn)`, which returns a function that stops listening.

- `wm` is the last argument of every handler.
- Handlers run in the order they were added, each with its own instruction budget.
- A handler that raises is logged. The rest still run.
- Any other name is a custom event, fired with [`wm:emit`](#emit).

### `"ready" (wm: Wm)` {#ready}

The config has loaded and has heard about everything that already exists: `added` for each output, `new_window` for each window, `new_layer` for each layer.

- Fires after every load, the first and each reload.

```lua
wm:on("ready", function()
	for _, existing in ipairs(wm.windows:all()) do
		print("window", existing.id, existing.app_id)
	end
end)
```

### `"unload" (wm: Wm)` {#unload}

A reload is about to replace this config. Anything the handler puts in [`wm.data`](#data) reaches the new one.

### `"session_locked" (wm: Wm)` {#session_locked}

Every output now shows the lock screen.

### `"session_unlocked" (wm: Wm)` {#session_unlocked}

The lock client unlocked. No seat has keyboard focus, so give it back to a window here.

### `"tick" (wm: Wm)` {#tick}

Whenever something happened, and at least every 20 ms. For polling that has no event of its own. It runs very often, so keep it short.

```lua
local last_count = wm.windows:count()
wm:on("tick", function()
	local count = wm.windows:count()
	if count ~= last_count then
		last_count = count
		print("windows:", count)
	end
end)
```

### `"overrun" (info: OverrunInfo, wm: Wm)` {#overrun}

A call into the config ran over [`wm.instruction_budget`](#instruction_budget) and was stopped.

- `info.source`: `"config"`, `"timer"`, `"socket"`, `"process"`, `"clipboard"`, or the name of the event whose handler it was.
- `info.traceback`: where it was stopped.
- `info.instructions`: how many it ran, counted in steps of 1000.
- The handler has a budget of its own. If it runs over too, `overrun` doesn't fire again.

```lua
wm:on("overrun", function(info)
	print("stopped", info.source, "after", info.instructions, "instructions")
end)
```
