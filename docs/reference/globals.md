# Globals

The names every config can use without a `require`.

## Values

### `wm: Wm` {#wm}

The compositor: windows, layers, outputs, input and the config's own events.

- A reload gives the new config a fresh `wm`. Listeners added by the old config are gone.

### `Key: table<string, Keysym>` {#key}

Keysyms by their xkb name, such as `Key.Return`, `Key.a`, `Key.F1` or `Key.XF86AudioRaiseVolume`. Compare them with a key event's [`raw_key`](./KeyEvent#raw_key) or [`key`](./KeyEvent#key).

- Case doesn't matter. When a name fits two keysyms the lowercase one wins, so `Key.A` is `Key.a`.

**Errors** for a name xkb doesn't know.

```lua
wm.input:on("key", function(event)
	if event.raw_key == Key.Return and event.modifiers.super and event.state == "pressed" then
		Process.spawn("foot")
	end
end)
```

### `Button: table<string, MouseButton>` {#button}

Mouse buttons by name: `Button.Left`, `Button.Right`, `Button.Middle`, `Button.Back` and `Button.Forward`. Compare them with a pointer event's `button`.

**Errors** for any other name.

## Classes

Every other global is a class. Calling it builds one from its parts. Other ways to build one are functions on the class, such as `Color.hsv`.

### `Point(x: number, y: number) -> Point` {#point-numbers}

A [point](./Point) in logical pixels.

```lua
local corner = Point(40, 30)
local nudged = corner + Point(0.5, 0)
```

### `Point(point: Point | table) -> Point` {#point-table}

A copy of a point, or a point from a table.

- The table has `x` and `y`, or two numbers in a row. `Point({ x = 1, y = 2 })` and `Point({ 1, 2 })` are the same.

### `Size(width: number, height: number) -> Size` {#size-numbers}

A [size](./Size) in logical pixels.

**Errors** for a negative width or height, and for NaN.

```lua
window:request_size(Size(800, 600))
```

### `Size(size: Size | table) -> Size` {#size-table}

A copy of a size, or a size from a table.

- The table has `width` and `height`, or two numbers in a row.

### `Rect(x: number, y: number, width: number, height: number) -> Rect` {#rect-numbers}

A [rectangle](./Rect) in logical pixels.

**Errors** for a negative width or height, and for a value that isn't finite.

### `Rect(position: Point, size: Size) -> Rect` {#rect-point-size}

A rectangle from its top-left corner and its size.

- `size` can be a table with `width` and `height`, or two numbers in a row.

**Errors** the same way as the four-number form.

```lua
local area = output:usable_area()
local size = Size(640, 400)
local centred = Rect(area:center() - Point(size.width / 2, size.height / 2), size)
```

### `Rect(rect: Rect | table) -> Rect` {#rect-table}

A copy of a rect, or a rect from a table.

- The table has `x`, `y`, `width` and `height`, or four numbers in a row.

### `Set(...: string) -> Set<string>` {#set}

A set holding the names given. A name given twice is held once.

- Reading a name it doesn't hold, as `set.name`, gives false.

```lua
local wanted = Set("keyboard", "pointer")
print(device.capabilities == wanted)
```

### `Modifiers(...: "shift" | "ctrl" | "alt" | "super" | "altgr") -> Modifiers` {#modifiers}

A set of modifiers to compare with `event.modifiers`. No names gives no modifiers held.

**Errors** for any other name.

```lua
local function bind(modifiers, key, action)
	bindings[#bindings + 1] = { modifiers = modifiers, key = Key[key], action = action }
end

bind(Modifiers("super", "shift"), "q", function() wm:quit() end)
```

### `Color(hex: string) -> Color` {#color}

A [colour](./Color) from `"#rrggbb"` or `"#rrggbbaa"`. `Color(r, g, b, a?)` takes channels from 0 to 1, and [`Color.hsv`](./Color#hsv) takes hue, saturation and value.

### `Insets(...: number) -> Insets` {#insets}

[Distances in from each side](./Insets), in CSS order: `Insets(all)`, `Insets(vertical, horizontal)`, `Insets(top, right, bottom, left)` or `Insets{ top = 8 }`.

### `Animated` {#animated}

[Animated values](./Animated) come from its functions: `Animated.spring`, `Animated.tween`, `Animated.throttle`, `Animated.delay` and `Animated.mix`. It can't be called.

### `Timer` {#timer}

[Timers](./Timer) come from `Timer.after` and `Timer.every`. `Timer.now` gives the time. It can't be called.

### `Process` {#process}

[`Process.spawn`](./Process#spawn) starts a program and [`Process.shell`](./Process#shell) runs a command line. Both return a [`Process`](./Process) to signal it with. `Process` itself can't be called.

### `DrawableRect(spec)`, `DrawableText(spec)`, `DrawableImage(spec)`, `DrawableWindow(spec)` {#drawables}

Make [drawables](./Drawable#constructors), things Hazel draws for the config. `DrawableRect{ ... }` with a table and no parentheses is the same call.

- [`DrawableText.measure`](./DrawableText#measure) measures text before it is drawn.

## Functions

### `print(...: any) -> nil` {#print}

Writes its arguments to Hazel's log instead of standard output.

- The line is `print():` followed by each argument through `tostring`, separated by tabs.
- It is logged at the info level.

```lua
print("windows open:", wm.windows:count())
```
