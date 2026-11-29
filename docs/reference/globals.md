# Globals

The names every config can use without a `require`.

## Values

### `wm: Wm` {#wm}

The compositor: windows, layers, outputs, input and the config's own events. A reload gives the new config a fresh `wm`, so listeners added by the old one are gone.

### `Key: table<string, Keysym>` {#key}

Keysyms by their xkb name, such as `Key.Return`, `Key.a`, `Key.F1` or `Key.XF86AudioRaiseVolume`. Compare them with a key event's `raw_key` or `key`.

The lookup ignores case and picks the lowercase keysym when a name is ambiguous, so `Key.A` is `Key.a`. A name xkb does not know raises an error.

```lua
wm.input:on("key", function(event)
	if event.raw_key == Key.Return and event.modifiers.super and event.state == "Pressed" then
		Process.spawn("foot")
	end
end)
```

### `Button: table<string, MouseButton>` {#button}

Mouse buttons by name: `Button.Left`, `Button.Right`, `Button.Middle`, `Button.Back` and `Button.Forward`, for pointer events and `pointer:button`. Any other name raises an error.

## Constructors

### `Point(x: number, y: number) -> Point` {#point-numbers}

A point in logical pixels. Fractions are kept, unlike a Rect's.

```lua
local corner = Point(40, 30)
local nudged = corner + Point(0.5, 0)
```

### `Point(point: Point | table) -> Point` {#point-table}

A copy of another point, or a point from a table with `x` and `y`, or with two numbers in a row: `Point({ x = 1, y = 2 })` and `Point({ 1, 2 })` are the same.

### `Rect(x: number, y: number, width: number, height: number) -> Rect` {#rect-numbers}

A rectangle of whole logical pixels. Each of the four numbers rounds to the nearest whole pixel on its own, so `Rect(1.4, 2.6, 10.5, 3)` is x 1, y 3, width 11, height 3.

A negative width or height raises an error, and so does a value that is not finite or an edge outside the 32-bit range.

### `Rect(position: Point, size: Size) -> Rect` {#rect-point-size}

The same, from a top-left corner and a size. Both round the same way. The size can be a table with `width` and `height`.

```lua
local area = output:usable_area()
local size = { width = 640, height = 400 }
local centred = Rect(area:center() - Point(size.width / 2, size.height / 2), size)
```

### `Rect(rect: Rect | table) -> Rect` {#rect-table}

A copy of a rect, or a rect from a table with `x`, `y`, `width` and `height`, or four numbers in a row.

## Tables

### `Anim: table` {#anim}

Makes [animated values](./Animated): `Anim.spring`, `Anim.tween`, `Anim.throttle`, `Anim.delay` and `Anim.mix`.

### `Timer: table` {#timer}

[Timers](./Timer): `Timer.after`, `Timer.every` and `Timer.now`.

### `Process: table` {#process}

[Starting and signalling processes](./Process): `Process.spawn` and `Process.kill`.

### `Text: table` {#text}

[Measuring text](./Text) before drawing it.

### `Drawable: table` {#drawable}

[Making drawables](./Drawable): rectangles, text, images and pictures of windows that Hazel draws for the config.

## Functions

### `print(...: any) -> nil` {#print}

Writes its arguments to Hazel's log at the info level, as `print():` followed by each argument through `tostring`, separated by tabs. It replaces Lua's own `print`, which would write to standard output.

```lua
print("windows open:", wm.windows:count())
```
