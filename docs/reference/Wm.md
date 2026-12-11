# Class `Wm`

The compositor, in the global `wm`. A reload gives the new config a fresh `wm`, without the old config's listeners.

Implements: <ReferenceIcon page="DataOwner" /> [`DataOwner`](./DataOwner).

## Properties

### `wm.name: string` <Badge type="info" text="read only" /> {#name}

Always `"Hazel"`.

### `wm.input: Input` <Badge type="info" text="read only" /> {#input}

Seats, keyboards, pointers, and their events.

### `wm.session_lock: SessionLock` <Badge type="info" text="read only" /> {#session_lock}

The lock screen.

### `wm.windows: WindowList` <Badge type="info" text="read only" /> {#windows}

Every window.

### `wm.layers: LayerList` <Badge type="info" text="read only" /> {#layers}

Panels, docks, wallpapers and launchers.

### `wm.outputs: OutputList` <Badge type="info" text="read only" /> {#outputs}

The monitors, or Hazel's own window when it runs nested.

### `wm.drawables: DrawableList` {#drawables}

Drawables in global coordinates, drawn on every output they overlap. Assigning a table replaces the whole list.

```lua
wm.drawables = {
	DrawableRect({ left = 0, top = 0, width = 200, height = 4, color = "#4c7899", z = 10 }),
}
```

### `wm.backdrop_color: Color | string | Animated` <Badge type="tip" text="kept on reload" /> {#backdrop_color}

What shows where nothing is drawn. Default `#1a1a1a`. The lock screen has [its own](./SessionLock#backdrop_color).

```lua
wm.backdrop_color = Animated.tween("#2e3440", 300)
```

### `wm.blur_radius: number` <Badge type="tip" text="kept on reload" /> {#blur_radius}

How far the blur reaches behind windows and panels that ask for one, such as a translucent terminal. Default 24, from 0 (off) to 192.

- Popups and the lock screen aren't blurred.
- A window's [`box.blur_radius`](./WindowBox#blur_radius) overrides it for that window. [`box.blur_behind`](./WindowBox#blur_behind) blurs a window that never asks, and a [`blur_request`](./Window#blur_request) handler can refuse one that does.

### `wm.is_reload: boolean` <Badge type="info" text="read only" /> {#is_reload}

False for the config Hazel loads at startup, true after a reload. For things that should happen once per session:

```lua
if not wm.is_reload then
	Process.spawn("waybar")
end
```

### `wm.compositor_dir: string` <Badge type="info" text="read only" /> {#compositor_dir}

The directory the running `main.lua` was loaded from: [your config's](/guide/growing#where-the-config-lives), or the setup screen's when you have none.

### `wm.config_dir: string` <Badge type="info" text="read only" /> {#config_dir}

Where Hazel looks for your `main.lua`: `$HAZEL_COMPOSITOR_DIR`, otherwise `~/.config/hazel`. It doesn't have to exist.

### `wm.wayland_display: string` <Badge type="info" text="read only" /> {#wayland_display}

The socket name apps connect to, such as `"wayland-1"`.

### `wm.is_session_locked: boolean` <Badge type="info" text="read only" /> {#is_session_locked}

True while the session is locked.

- Key handlers still run while it is true. A binding that shouldn't work on the lock screen checks it first.

### `wm.instruction_budget: integer` {#instruction_budget}

See [Instruction budget](./instruction-budget).

## Methods

### `wm:screenshot(path: string, output: Output?, options: { cursor: boolean? }?) -> nil` {#screenshot}

Writes a PNG of `output`, or of the main output. The cursor is left out unless `cursor = true`.

- Nested, the main output is the window. On a tty it is the first output that is drawn.
- An ignored output can't be pictured, and neither can a powered-off one on a tty. The error is logged.
- The image is in physical pixels.
- It returns before the file exists.

```lua
wm:screenshot("/tmp/hazel-output.png", output, { cursor = true })
```

### `wm:import_environment(variables: table) -> string[]` {#import_environment}

Sets environment variables for services that systemd and D-Bus start later. Returns the errors, empty when it worked.

- `hazel session` on a tty already does this for `WAYLAND_DISPLAY`, `XDG_CURRENT_DESKTOP` and `XDG_SESSION_TYPE`. See [the session environment](/guide/recipes/session#what-systemd-and-d-bus-see).

```lua
wm:import_environment({ XDG_CURRENT_DESKTOP = "hazel" })
```

### `wm:reload() -> nil` {#reload}

Loads the config again once the current handler has returned: [`unload`](#unload) on the old config, then [`ready`](#ready) on the new one.

- If the new config fails to load, the old one keeps running and the error is [shown](/guide/debugging#when-the-config-has-an-error).

### `wm:quit() -> nil` {#quit}

Stops Hazel, and every process it started.

```lua
wm.input:on("key", function(event)
	if event.raw_key == Key.Escape and event.modifiers.super and event.modifiers.shift then
		wm:quit()
	end
end)
```

### `wm:emit(name: string, ...: any) -> nil` {#emit}

Fires an event of your own. The handlers run before `emit` returns.

```lua
wm:on("layout_changed", function(layout)
	print("layout is now", layout)
end)

wm:emit("layout_changed", "master")
```

## Events

Listen with `wm:on(name, fn)`, which returns a function that stops listening. A handler that raises is logged, and the rest still run.

### `"ready" (wm: Wm)` {#ready}

After every load, once the config has heard about every output, window and layer that already exists.

```lua
wm:on("ready", function()
	for _, existing in ipairs(wm.windows:to_list()) do
		print("window", existing.id, existing.app_id)
	end
end)
```

### `"unload" (wm: Wm)` {#unload}

A reload is about to replace this config. Anything the handler puts in [`wm.data`](./DataOwner#data) reaches the new one.

### `"session_locked" (wm: Wm)` {#session_locked}

Every output now shows the lock screen.

### `"session_unlocked" (wm: Wm)` {#session_unlocked}

The session unlocked. No seat has keyboard focus, so give it back to a window here.

### `"tick" (wm: Wm)` {#tick}

At least every 20 ms. For polling what has no event of its own, so keep it short.

### `"overrun" (info: OverrunInfo, wm: Wm)` {#overrun}

A call into the config ran over its [instruction budget](./instruction-budget) and was stopped.

- `info.source`: `"config"`, `"timer"`, `"socket"`, `"process"`, `"clipboard"`, or the event's name.
- `info.traceback`: where it was stopped.
- `info.instructions`: how many it ran.

```lua
wm:on("overrun", function(info)
	print("stopped", info.source, "after", info.instructions, "instructions")
end)
```
