# Class `Window`

A toplevel window of a Wayland client, from [`wm.windows`](./WindowList).

A window exists from the moment the app creates it, before it has drawn anything. Hazel puts it at 0,0 and does nothing else with it. Where it goes, how big it is drawn and what it looks like is up to the config, usually in a `new_window` handler:

```lua
wm.windows:on("new_window", function(window)
	window.decoration = "server"
	window.box.corner_radius = 8
	window:on("first_content", function()
		local area = wm.outputs:get(1):usable_area()
		local size = window.size
		window.box.position = area:center() - Point(size.width / 2, size.height / 2)
		wm.input.seats:get(1):focus(window)
	end)
	window:on("closed", function()
		window.box.opacity = Anim.tween(0, 160)
	end)
end)
```

Two `Window` values for the same window compare equal with `==`, so a window can be looked up in a list or compared with `seat:focused()`.

## Properties

### `window.box: WindowBox` {#box}

Where and how the window is drawn: position, size, opacity, corner radius and whether it is shown. Each of these can be animated. See [WindowBox](./WindowBox).

```lua
window.box.position = Anim.spring(Point(100, 80))
window.box.size = Anim.spring({ width = 800, height = 600 })
window:request_size({ width = 800, height = 600 })
```

Moving or resizing the box does not tell the app anything. To have the app draw at a new size, call [`window:request_size`](#request_size) as well, as `test/arrange.lua` does.

### `window.size: Size?` <Badge type="info" text="read only" /> {#size}

The size the app last committed: its window geometry, which leaves out shadows the app draws around itself. nil until the window has content.

This is the size the app chose, which is not always the one it was asked for. After a [`request_size`](#request_size) it changes when the app answers, and the [`resized`](#resized) event fires then.

```lua
local committed = window.size
local frame = committed and Rect(window.box.position:target(), committed)
```

### `window.min_size: Size` <Badge type="info" text="read only" /> {#min_size}

The smallest size the app says it can be, set with xdg_toplevel `set_min_size`. 0 on an axis means no limit, and both are 0 once the window is closed.

Hazel does not enforce it. A config that asks for sizes itself can respect it:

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

The largest size the app says it can be, set with xdg_toplevel `set_max_size`. 0 on an axis means no limit, and both are 0 once the window is closed. Like `min_size`, it is only information.

### `window.layer: "below" | "normal" | "above"` {#layer}

Which band of the stack the window is in, `"normal"` by default. Every `"above"` window is drawn over every `"normal"` one, and every `"normal"` one over every `"below"` one. Within a band the windows keep their order, and [`raise`](#raise) only moves a window to the top of its own band.

Any other value raises an error.

```lua
window.layer = "above"
```

### `window.activated: boolean` {#activated}

Whether the app draws itself as the active window, with a highlighted title bar or a blinking cursor for example. It is the same flag as `window.states:has("activated")`, and it reaches the app with the next configure.

Hazel never sets it by itself, and it is separate from keyboard focus: a window can have focus and look inactive, or the other way round. Taskbars see it through wlr-foreign-toplevel.

```lua
window:on("focus", function(window)
	window.activated = #window.focused_seats > 0
end)
```

### `window.decoration: "server" | "client" | "none"` {#decoration}

Who draws the title bar and borders, sent to apps that use xdg-decoration. `"server"` asks the app to leave them out, `"client"` asks it to draw its own, and `"none"` means no mode has been set.

Hazel draws no title bar of its own. With `"server"`, the config draws one with [drawables](#drawables), as `test/windower.lua` does. Apps that don't use xdg-decoration ignore the setting. Any other value raises an error.

### `window.input: "drawn" | "target" | Rect | Animated | nil` {#input}

The box where the window takes pointer input. The whole window is mapped onto it, through its offset and scale.

- `"drawn"`, the default: the drawn box.
- `"target"`: the target of `box.position`, with the app's size.
- a Rect, plain or animated: a box in global coordinates. It reads back as an Animated.
- nil: no input.

```lua
window.input = Rect(0, 0, 400, 300)
```

`wm.windows:under`, `pointer:window_under` and `wm.input:target_under` use this box too. While a button is held, the mapping from the press stays, so a drag inside a scaled window moves 1:1.

`"target"` is useful while a window slides into place: clicks land where the window will be, not where it is drawn this frame. Any other string raises an error.

### `window.title: string?` <Badge type="info" text="read only" /> {#title}

The title the app set, nil until it sets one. After the window closes it still reads the last title. [`title_changed`](#title_changed) fires when it changes.

### `window.app_id: string?` <Badge type="info" text="read only" /> {#app_id}

The app's id, such as `"foot"` or `"org.gnome.Nautilus"`, nil until the app sets one. Like `title`, it keeps its last value after the window closes, and [`app_id_changed`](#app_id_changed) fires when it changes.

```lua
wm.windows:on("new_window", function(window)
	window:on("app_id_changed", function(window)
		if window.app_id == "mpv" then window.layer = "above" end
	end)
end)
```

### `window.kind: "window"` <Badge type="info" text="read only" /> {#kind}

Always `"window"`. Layers read `"layer"`, so code that gets either one, such as the result of `wm.input:target_under` or `seat:focused()`, can tell them apart.

```lua
local target = wm.input:target_under(pointer:position())
if target and target.kind == "window" then target:raise() end
```

### `window.id: integer` <Badge type="info" text="read only" /> {#id}

A number for the window, unique for the whole session and never reused. A window keeps its id across reloads, so it works as a key in [`wm.store`](./Wm), where window values themselves can't be kept.

### `window.parent: Window?` <Badge type="info" text="read only" /> {#parent}

The window this one belongs to, such as the main window of a dialog. The app sets it with xdg_toplevel `set_parent`. nil when there is none. [`parent_changed`](#parent_changed) fires when the app changes it.

`test/arrange.lua` uses it to float dialogs over their parent instead of tiling them.

### `window.has_content: boolean` <Badge type="info" text="read only" /> {#has_content}

True once the app has committed a buffer. It turns true just before [`first_content`](#first_content) fires and stays true.

### `window.focused_seats: Seat[]` <Badge type="info" text="read only" /> {#focused_seats}

The seats whose keyboard focus is on the window, sorted by name. Empty when no seat has it. With one seat this is a quick way to ask whether the window has focus.

### `window.states: WindowStates` {#states}

The xdg_toplevel states the app is told about: maximized, fullscreen, tiled edges, resizing, activated and suspended. See [WindowStates](./WindowStates).

### `window.drawables: DrawableList` {#drawables}

Drawables that are drawn with the window and follow its box as it moves and resizes, animated or not. A `z` of 0 or more is in front of the window and below its popups; below 0 is behind it. Assigning a table of drawables replaces them all.

They go when the window does, after its close animation.

```lua
window.drawables:add(Drawable.rect({
	left = -2, right = -2, top = -2, bottom = -2,
	z = -1, radius = 10, fill = "#88c0d0ff",
}))
```

## Methods

### `window:close() -> nil` {#close}

Asks the app to close the window. The app may ask to save first, or ignore it. The window only goes away when the app destroys it, and then [`closed`](#closed) fires.

```lua
wm.input:on("key", function(event)
	if event.state == "Pressed" and event.modifiers.super and event.raw_key == Key.q then
		local focused = seat:focused()
		if focused and focused.kind == "window" then focused:close() end
		event:prevent_default()
	end
end)
```

### `window:raise() -> nil` {#raise}

Puts the window on top of the others in its [layer](#layer). A hidden window is not moved.

### `window:request_size(size: Size | Animated | nil) -> nil` {#request_size}

The size the app is told. nil tells it no size, so it picks its own, and a new request replaces a running animated one. A plain size goes out with the next configure.

An animated size is sent each time its rounded value changes, and once more when it settles. Wrap it in `Anim.throttle` to send fewer.

The app answers by committing a size, which [`window.size`](#size) reads. It may pick another one: a terminal rounds to whole cells.

```lua
window:request_size(Anim.throttle(Anim.spring({ width = 900, height = 600 }), 50))
```

### `window:on(event: string, fn: function) -> function` {#on}

Listens for one of the [events](#events) or [requests](#requests) of this window. The returned function stops listening. An unknown event name raises an error that lists the known ones. Listeners are dropped after [`closed`](#closed).

## Events

Listen with `window:on(name, fn)`, which returns a function that stops listening. Every handler gets the window first.

### `"first_content" (window: Window)` {#first_content}

The app committed its first buffer. [`window.size`](#size) is known from here on, so this is the place to position the window.

```lua
window:on("first_content", function(window)
	local area = wm.outputs:get(1):usable_area()
	window.box.position = Point(area.x + 40, area.y + 40)
end)
```

### `"resized" (window: Window)` {#resized}

`window.size` changed, whether the app did it on its own or answered `request_size`. It fires once per change, not for moves and not with the first content.

```lua
window:on("resized", function(window)
	window.box.size = Anim.spring(window.size)
end)
```

### `"closed" (window: Window)` {#closed}

The app destroyed the window. It is already gone from `wm.windows`. `title` and `app_id` still read their last values. Its listeners go after this event.

Without animations it disappears at once, drawables too. If the handler starts animations on it that have not settled when it returns:

- its last frame stays drawn, without input, until they settle;
- it stays right below the window that was above it when it closed, or on top if there is no such window any more;
- its drawables stay with that last frame and go when it settles.

```lua
window:on("closed", function(window)
	local drawn = window.box.size:now()
	window.box.opacity = Anim.tween(0, 160)
	window.box.size = Anim.tween({ width = drawn.width * 0.9, height = drawn.height * 0.9 }, 160)
end)
```

### `"focus" (window: Window, seat: Seat, focused: boolean)` {#focus}

`seat`'s keyboard focus moved onto the window (`focused` is true) or off it. Moving from one window to another tells the one it left first. It fires after the change, so `window.focused_seats` already has the new answer.

### `"title_changed" (window: Window)` {#title_changed}

The app set a new title. `window.title` has it.

```lua
window:on("title_changed", function(window)
	print(window.title)
end)
```

### `"app_id_changed" (window: Window)` {#app_id_changed}

The app set a new app id. `window.app_id` has it.

### `"parent_changed" (window: Window)` {#parent_changed}

The app set or cleared its parent. `window.parent` has the new one.

### `"bell" (window: Window)` {#bell}

The app rang the bell for this window, or for one of its popups, through xdg-system-bell. A bell without a window is not passed on. Hazel makes no sound itself.

## Requests

Requests are events in which the app asks for something. Hazel does nothing on its own; the handler decides whether to do it. Listen to them with `window:on(name, fn)` like the events.

### `"move_request" (window: Window, request: WindowDragRequest)` {#move_request}

The app asks to be dragged, usually because its own title bar was pressed. It only comes while a pointer button is held. `request.pointer` is the pointer doing it.

```lua
window:on("move_request", function(window, request)
	local start = request.pointer:position()
	local origin = window.box.position:target()
	local stop
	stop = wm.input:on("pointer_move", function(event)
		if #event.pointer:buttons() == 0 then return stop() end
		window.box.position = origin + (event.position - start)
	end)
end)
```

### `"resize_request" (window: Window, request: WindowDragRequest)` {#resize_request}

The app asks to be resized by dragging an edge. `request.edges` says which one. Like `move_request`, it only comes while a pointer button is held.

### `"maximize_request" (window: Window)` {#maximize_request}

The app, or a taskbar through wlr-foreign-toplevel, asks for the window to be maximized.

```lua
window:on("maximize_request", function(window)
	local area = wm.outputs:get(1):usable_area()
	window.states:set("maximized", true)
	window.box.position = Point(area.x, area.y)
	window:request_size({ width = area.width, height = area.height })
end)
```

### `"unmaximize_request" (window: Window)` {#unmaximize_request}

The app or a taskbar asks to leave the maximized state.

### `"fullscreen_request" (window: Window, output: Output?)` {#fullscreen_request}

The app or a taskbar asks for fullscreen. `output` is the output it asked for, or nil when it left the choice to Hazel.

### `"unfullscreen_request" (window: Window)` {#unfullscreen_request}

The app or a taskbar asks to leave fullscreen.

### `"minimize_request" (window: Window)` {#minimize_request}

The app or a taskbar asks to be minimized. Hiding the window with [`box.visible`](./WindowBox#visible) is how `test/arrange.lua` does it, and taskbars then see it as minimized.

```lua
window:on("minimize_request", function(window)
	window.box.visible = false
end)
```

### `"unminimize_request" (window: Window)` {#unminimize_request}

A taskbar asks for a minimized window back. Apps themselves can't send this one; it only comes through wlr-foreign-toplevel.

### `"activation_request" (window: Window, token_age_ms: integer?)` {#activation_request}

The app, or another app on its behalf, asks for the window to be focused through xdg-activation. Tokens of any age come through, and the handler decides whether an old one counts: `token_age_ms` is how long ago the token was made.

A taskbar asking through wlr-foreign-toplevel has no token, so `token_age_ms` is nil.

```lua
window:on("activation_request", function(window, token_age_ms)
	if token_age_ms == nil or token_age_ms < 3000 then
		seat:focus(window)
		window:raise()
	end
end)
```

### `"decoration_request" (window: Window)` {#decoration_request}

The app started using xdg-decoration, asked for a mode or unset it. The mode it asked for is not passed on. Hazel does not answer by itself: set [`window.decoration`](#decoration) here, or earlier in `new_window` as `test/arrange.lua` does.
