# Class `Wm`

The compositor as the config sees it, in the global `wm`. Every list, the input, the session lock and the config's own events hang off it.

```lua
wm.store.launches = wm.store.launches or 0

wm.input:on("key", function(event)
	if event.state ~= "Pressed" or not event.modifiers.super then return end
	if event.raw_key == Key.r and event.modifiers.shift then
		event:prevent_default()
		wm:reload()
	elseif event.raw_key == Key.t then
		event:prevent_default()
		wm.store.launches = wm.store.launches + 1
		Process.spawn("foot")
	end
end)

wm:on("ready", function()
	print("reloaded:", wm.is_reload, "terminals started:", wm.store.launches)
end)
```

## Properties

### `wm.name: string` <Badge type="info" text="read only" /> {#name}

Always `"Hazel"`.

### `wm.input: Input` <Badge type="info" text="read only" /> {#input}

Seats, keyboards, pointers and the input events: keys, pointer motion, buttons, scrolling and gestures.

### `wm.session_lock: SessionLock` <Badge type="info" text="read only" /> {#session_lock}

The lock screen: whether one is up and the surfaces it shows.

### `wm.windows: WindowList` <Badge type="info" text="read only" /> {#windows}

Every toplevel window, bottom of the stack first, and the `new_window` event.

### `wm.layers: LayerList` <Badge type="info" text="read only" /> {#layers}

Layer surfaces: panels, docks, wallpapers and launchers.

### `wm.outputs: OutputList` <Badge type="info" text="read only" /> {#outputs}

The monitors, or the one window Hazel draws into when it runs nested.

### `wm.drawables: DrawableList` {#drawables}

Drawables placed in the global layout, the same coordinates windows have, and drawn on every output they overlap. Assigning a table replaces the whole list. A reload empties it.

```lua
wm.drawables = {
	Drawable.rect({ left = 0, top = 0, width = 200, height = 4, fill = "#4c7899", z = 10 }),
}
```

### `wm.is_reload: boolean` <Badge type="info" text="read only" /> {#is_reload}

False for the config Hazel loads when it starts, true for every load after that: `wm:reload()` or a change to a file in the config directory. Use it for what should happen once per session, such as starting a panel or noting when the session began.

```lua
if not wm.is_reload then
	wm.store.session_started_ms = Timer.now()
end
```

### `wm.wayland_display: string` <Badge type="info" text="read only" /> {#wayland_display}

The name of the socket clients connect to, such as `"wayland-1"`. Hazel sets `WAYLAND_DISPLAY` to it in its own environment, so processes it starts inherit it.

### `wm.is_session_locked: boolean` <Badge type="info" text="read only" /> {#is_session_locked}

True from the moment a lock client asks to lock until it unlocks, which includes the short time before every output shows a lock surface. Key handlers still run while it is true, so a binding that should not work on the lock screen checks it first.

### `wm.store: table` {#store}

A table that survives reloads. It is the one place to keep state the next config needs, such as which output a window was on.

It holds booleans, numbers, strings, Points, Sizes, Rects and tables of those, up to 32 levels deep. At a reload it is copied into the new config, so the new one gets equal values, not the same tables. A store that holds anything else, such as a function or a Window, stops the reload: the error is logged and the current config keeps running.

```lua
wm.store.arrange = wm.store.arrange or {}
local saved = wm.store.arrange
saved.outputs = saved.outputs or {}
```

### `wm.instruction_budget: integer` {#instruction_budget}

How many Lua instructions one call from Hazel into Lua may run before it is stopped. The default is 500000 and the least is 1000; assigning less raises an error. Each load starts at the default again. See [Instruction budget](./instruction-budget).

## Methods

### `wm:screenshot(path: string, output: Output?, options: { cursor: boolean? }?) -> nil` {#screenshot}

Writes a PNG of `output`, or of the main output when it is left out, the next time that output draws a frame. The image is in physical pixels, so a scaled output gives a larger image than its logical size. Cursors are left out unless `cursor = true`, and any other option raises an error.

The call returns before the file exists, and a file that cannot be written is reported in the log. Only the nested backend takes screenshots; on a tty the request is never served.

```lua
wm:screenshot("/tmp/hazel-output.png", output, { cursor = true })
```

### `wm:import_environment(variables: table) -> string[]` {#import_environment}

Pushes environment variables to the systemd user manager and to D-Bus activation, so services started later see them. Keys must be valid variable names (letters, digits and `_`, not starting with a digit), or it raises an error before running anything.

It waits for both commands, up to 2 seconds each, and returns their errors, empty when both worked. On a tty Hazel already pushes `WAYLAND_DISPLAY`, `XDG_CURRENT_DESKTOP` and `XDG_SESSION_TYPE` itself; see [the session environment](/guide/running#the-session-environment).

```lua
local errors = wm:import_environment({ XDG_CURRENT_DESKTOP = "hazel" })
for _, problem in ipairs(errors) do print(problem) end
```

### `wm:reload() -> nil` {#reload}

Reloads the config once the current call into Lua has returned. `unload` fires on the old config first, then the new one loads, then `ready` fires on it.

If the new config fails to load, the error is logged and the old one keeps running, but its `unload` handlers have already run.

### `wm:quit() -> nil` {#quit}

Stops Hazel once the current call into Lua has returned. Processes started with `Process.spawn` get SIGTERM, and SIGKILL half a second later if they are still running. `unload` does not fire.

```lua
wm.input:on("key", function(event)
	if event.raw_key == Key.Escape and event.modifiers.super and event.modifiers.shift then
		wm:quit()
	end
end)
```

## Events

Listen with `wm:on(name, fn)`. It returns a function that stops listening. Handlers run in the order they were added, each with its own instruction budget, and one that raises an error is logged without stopping the others.

### `"ready" ()` {#ready}

The config has loaded and been told about what already exists: `added` fired for each output, `new_window` for each window and `new_layer` for each layer. It fires after every load, the first one and every reload, so code that needs the whole picture goes here.

```lua
wm:on("ready", function()
	for _, existing in ipairs(wm.windows:all()) do
		print("window", existing.id, existing.app_id)
	end
end)
```

### `"unload" ()` {#unload}

A reload is about to replace this config. The handlers run in the old config; anything they put in `wm.store` reaches the new one.

### `"session_locked" ()` {#session_locked}

Every output now shows a surface from the lock client, and the session counts as locked.

### `"session_unlocked" ()` {#session_unlocked}

The lock client unlocked. Every seat's keyboard focus has been cleared, so give focus back to a window here.

### `"tick" ()` {#tick}

Each pass of Hazel's event loop: whenever something happened, and at least every 20 ms. Use it for polling that has no event of its own, and keep it short, since it runs very often.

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

### `"overrun" (info: OverrunInfo)` {#overrun}

A call into Lua ran over `wm.instruction_budget` and was stopped. `info.source` is `"config"`, `"timer"`, `"socket"`, `"process"`, `"clipboard"` or the name of the event whose handler it was. `info.traceback` is where it was stopped, and `info.instructions` is how many it ran, counted in steps of 1000.

The handler gets a budget of its own. If it runs over too, `overrun` does not fire again.

```lua
wm:on("overrun", function(info)
	print("stopped", info.source, "after", info.instructions, "instructions")
end)
```
