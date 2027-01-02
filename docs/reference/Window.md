# Class `Window` <Badge type="tip" text="storable in data" />

An app's window, from [`wm.windows`](./WindowList).

Implements: <ReferenceIcon page="DataOwner" /> [`DataOwner`](./DataOwner).

- It exists before the app has drawn anything.
- It starts at 0,0.

Keeping a `Window` does not keep the window around. Once it is gone, which is after its [`closed`](#closed) handlers and any animation they started:

- `id` and `kind` stay; its other values and those of its `box` read nil, while `has_content` and every state read false
- `focused_seats` is empty and nothing in `drawables` is drawn
- `close()`, `request_size()`, `box:raise()` and assigning a property do nothing

Where it goes and how it looks is up to the config, usually in a `new_window` handler:

```lua
wm.windows:on("new_window", function(window)
	window.decoration = "server"
	window.box.corner_radius = 8
	window:on("first_content", function(window)
		local area = wm.outputs[1]:usable_area()
		local size = window.size
		window.box.position = area:center() - Point(size.width / 2, size.height / 2)
		wm.input.seats:default():focus(window)
	end)
	window:on("closed", function(window)
		window.box.opacity = Animated.tween(0, 160)
	end)
end)
```

## Properties

### `window.box: WindowBox` <Badge type="info" text="read only" /> {#box}

Where and how the window is drawn. See [WindowBox](./WindowBox).

- Stacking is [`box.z`](./WindowBox#z) and [`box:raise()`](./WindowBox#raise). Click-through is [`box.input`](./WindowBox#input).
- Moving or resizing the box tells the app nothing. Call [`request_size`](#request_size) for the app to draw at a new size.

```lua
window.box.position = Animated.spring(Point(100, 80))
window.box.size = Animated.spring({ width = 800, height = 600 })
window:request_size({ width = 800, height = 600 })
```

### `window.size: Size?` <Badge type="info" text="read only" /> {#size}

The size the app last drew at, without the shadows it draws around itself.

- nil until the window has content.
- The app picks it, so it may differ from what [`request_size`](#request_size) asked for. [`resized`](#resized) fires when it changes.

```lua
local drawn_size = window.size
local frame = drawn_size and Rect(window.box.position(), drawn_size)
```

### `window.min_size: Size` <Badge type="info" text="read only" /> {#min_size}

The smallest size the app says it can be.

- 0 on an axis means no limit. Both are 0 once the window is closed.
- Hazel doesn't enforce it. A config that sizes windows can:

```lua
local function within_limits(window, width, height)
	local smallest, largest = window.min_size, window.max_size
	width = math.max(width, smallest.width)
	height = math.max(height, smallest.height)
	if largest.width > 0 then width = math.min(width, largest.width) end
	if largest.height > 0 then height = math.min(height, largest.height) end
	return { width = width, height = height }
end

window:request_size(within_limits(window, 300, 200))
```

### `window.max_size: Size` <Badge type="info" text="read only" /> {#max_size}

The largest size the app says it can be. Same rules as [`min_size`](#min_size).

### `window.decoration: "server" | "client" | "none"` {#decoration}

Who draws the title bar and borders. `"server"` asks the app to leave them out, `"client"` asks it to draw its own.

- `"none"`: no mode has been set, or the app has since destroyed its decoration object.
- Hazel draws no title bar. With `"server"`, draw one with [drawables](#drawables).
- Apps that don't support this setting ignore it.

**Errors** for any other value.

### `window.title: string?` <Badge type="info" text="read only" /> {#title}

The title the app set.

- nil until the app sets one.
- After the window closes it still reads the last title.

### `window.app_id: string?` <Badge type="info" text="read only" /> {#app_id}

The app's id, such as `"foot"` or `"org.gnome.Nautilus"`.

- nil until the app sets one.
- After the window closes it still reads the last id.

```lua
wm.windows:on("new_window", function(window)
	window:on("app_id_changed", function(window)
		if window.app_id == "mpv" then window.box.z = 1 end
	end)
end)
```

### `window.kind: "window"` <Badge type="info" text="read only" /> {#kind}

Always `"window"`. Layers read `"layer"`, which tells the two apart in what `wm.input:target_under` and `seat:focused()` return.

```lua
local target = wm.input:target_under(pointer.position:now())
if target and target.kind == "window" then target.box:raise() end
```

### `window.id: integer` <Badge type="info" text="read only" /> {#id}

A number unique to the window for the whole session, never reused.

### `window.parent: Window?` <Badge type="info" text="read only" /> {#parent}

The window this one belongs to, such as the main window of a dialog.

- nil when there is none.
- The app sets it. A portal dialog, such as a file picker, gets the window of the app that asked for it, through the xdg-foreign protocol.

### `window.has_content: boolean` <Badge type="info" text="read only" /> {#has_content}

Whether the app has drawn anything yet. Turns true just before [`first_content`](#first_content) and stays true.

### `window.focused_seats: Seat[]` <Badge type="info" text="read only" /> {#focused_seats}

The seats whose keyboard focus is on the window, sorted by name. Empty when none.

### `window.states: WindowStates` <Badge type="info" text="read only" /> {#states}

The states the app is told about, such as maximized or fullscreen. See [WindowStates](./WindowStates).

- Whether the app draws itself as active is the `"activated"` state here.

### `window.drawables: DrawableList` {#drawables}

Drawables that move and resize with the window's box. See [DrawableList](./DrawableList).

- `z` of 0 or more is in front of the window and below its popups. Below 0 is behind it.
- Assigning a table of drawables replaces them all.
- They go when the window does, after its close animation.

```lua
window.drawables:add(DrawableRect({
	left = -2, right = -2, top = -2, bottom = -2,
	z = -1, radius = 10, color = "#88c0d0ff",
}))
```

## Methods

### `window:close() -> nil` {#close}

Asks the app to close the window. The app may ask to save first, or ignore it.

- The window is gone only when [`closed`](#closed) fires.

```lua
wm.input:on("key", function(event)
	if event.pressed and event.modifiers.super and event.raw_key == Key.q then
		local focused = seat:focused("window")
		if focused then focused:close() end
		event:prevent_default()
	end
end)
```

### `window:request_size(size: Size | Animated | nil) -> nil` {#request_size}

Tells the app what size to draw at. [`window.size`](#size) reads what it drew, which may differ: a terminal keeps to whole cells.

- nil lets the app pick its own size.
- With no argument at all, it asks for the size [`box.size`](./WindowBox#size) is heading to. When `box.size` is nil, that is the size the app drew already, so nothing changes. An explicit `nil`, such as a variable that is nil, still lets the app pick.
- A new request replaces a running animated one.
- A new size waits until the app has drawn the one sent before, or for 200 ms, and only the newest one is sent. Wrap an animated size in `Animated.throttle` to send fewer still.

```lua
window:request_size(Animated.throttle(Animated.spring({ width = 900, height = 600 }), 50))
```

### `window:on(event: string, fn: function) -> function` {#on}

Listens for one of the [events](#events) or [requests](#requests).

- Listeners are dropped after [`closed`](#closed).

**Errors** for an unknown event name. The message lists the known ones.

## Events

Listen with `window:on(name, fn)`, which returns a function that stops listening. The window is always the last argument.

### `"first_content" (window: Window)` {#first_content}

The app drew for the first time. [`window.size`](#size) is known from here on, so this is where to place the window.

- After a reload it fires again for every window that has drawn, right after [`new_window`](./WindowList#new_window).

```lua
window:on("first_content", function(window)
	local area = wm.outputs[1]:usable_area()
	window.box.position = area.position + Point(40, 40)
end)
```

### `"resized" (window: Window)` {#resized}

[`window.size`](#size) changed, on the app's own or in answer to `request_size`.

- Not for moves, and not with the first content.

```lua
window:on("resized", function(window)
	window.box.size = Animated.spring(window.size)
end)
```

### `"closed" (window: Window)` {#closed}

The app destroyed the window.

- It is already gone from `wm.windows`.
- Its listeners are dropped after this event.

Without animations it disappears at once, drawables too. If the handler starts animations on it:

- its last frame stays on screen, without input, until they settle;
- it keeps its place in the stack;
- its drawables stay until then too.

```lua
window:on("closed", function(window)
	local drawn = window.box.size:now()
	window.box.opacity = Animated.tween(0, 160)
	window.box.size = Animated.tween(drawn * 0.9, 160)
end)
```

### `"focus" (seat: Seat, focused: boolean, window: Window)` {#focus}

`seat`'s keyboard focus moved onto the window (`focused` is true) or off it.

- When focus moves between windows, the one it left hears first.
- It also fires with `focused` false when the seat's keyboard is unplugged or moved to another seat.
- [`window.focused_seats`](#focused_seats) is already up to date.

### `"title_changed" (window: Window)` {#title_changed}

The app set a new [`title`](#title).

```lua
window:on("title_changed", function(window)
	print(window.title)
end)
```

### `"app_id_changed" (window: Window)` {#app_id_changed}

The app set a new [`app_id`](#app_id).

### `"parent_changed" (window: Window)` {#parent_changed}

The app set or cleared its [`parent`](#parent). With a parent from another app, as a portal dialog has, it's also cleared when that app withdraws it or quits.

### `"bell" (window: Window)` {#bell}

The app rang the bell for this window or one of its popups. Hazel makes no sound itself.

## Requests

The app, or a taskbar, asks for something. Nothing happens unless the handler does it, apart from the drags in `move_request` and `resize_request`. Listen with `window:on(name, fn)`, as for events.

### `"move_request" (request: WindowDragRequest, window: Window)` {#move_request}

The app asks to be dragged, usually because its title bar was pressed or touched. Hazel moves it with the pointer or the finger after the handlers run, unless one calls [`request:prevent_default()`](./WindowDragRequest#prevent_default).

- Only comes while a pointer button is held or a finger is down.
- [`request.pointer`](./WindowDragRequest#pointer) is nil when a finger started it.

```lua
window:on("move_request", function(request, window)
	if window.app_id == "mpv" then request:prevent_default() end
end)
```

### `"resize_request" (request: WindowDragRequest, window: Window)` {#resize_request}

The app asks to be resized by dragging an edge. [`request.edges`](./WindowDragRequest#edges) says which. Hazel resizes it with the pointer or the finger after the handlers run, unless one calls [`request:prevent_default()`](./WindowDragRequest#prevent_default).

- Only comes while a pointer button is held or a finger is down.
- [`request.pointer`](./WindowDragRequest#pointer) is nil when a finger started it.

### `"maximize_request" (window: Window)` {#maximize_request}

The app or a taskbar asks for the window to be maximized.

```lua
window:on("maximize_request", function(window)
	local area = wm.outputs[1]:usable_area()
	window.states:set("maximized", true)
	window.box.position = area.position
	window:request_size(area.size)
end)
```

### `"unmaximize_request" (window: Window)` {#unmaximize_request}

The app or a taskbar asks to leave maximized.

### `"fullscreen_request" (output: Output?, window: Window)` {#fullscreen_request}

The app or a taskbar asks for fullscreen.

- `output` is the output it asked for. nil when it left the choice to the config.

### `"unfullscreen_request" (window: Window)` {#unfullscreen_request}

The app or a taskbar asks to leave fullscreen.

### `"minimize_request" (window: Window)` {#minimize_request}

The app or a taskbar asks to be minimized. Hiding the window with [`box.visible`](./WindowBox#visible) shows it as minimized to taskbars.

```lua
window:on("minimize_request", function(window)
	window.box.visible = false
end)
```

### `"unminimize_request" (window: Window)` {#unminimize_request}

A taskbar asks for a minimized window back. Apps can't send this one.

### `"activation_request" (token_age_ms: integer?, window: Window)` {#activation_request}

The app, or another app on its behalf, asks for the window to get focus.

- `token_age_ms` is the age of the app's activation token. Old tokens come through too, so the handler decides what is too old.
- nil when a taskbar asks.

```lua
window:on("activation_request", function(token_age_ms, window)
	if token_age_ms == nil or token_age_ms < 3000 then
		seat:focus(window)
		window.box:raise()
	end
end)
```

### `"decoration_request" (window: Window)` {#decoration_request}

The app asked about decorations. The mode it wants isn't passed on.

- Hazel doesn't answer. Set [`window.decoration`](#decoration) here, or earlier in `new_window`.
