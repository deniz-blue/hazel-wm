# Class `Animated`

A value that moves over time. Assign it to a window or drawable property that takes one.

A window springs into its tile, and fades out when it closes:

```lua
local spring = { stiffness = 220, damping_ratio = 0.78 }

local function move_into(target, tile)
	target.box.area = Animated.spring(tile, spring)
	target:request_size()
end

wm.windows:on("new_window", function(opened)
	opened:on("closed", function(closed)
		closed.box.opacity = Animated.tween(0, 160)
	end)
end)
```

Numbers, [Points](./Point), [Sizes](./Size), [Rects](./Rect), [Insets](./Insets) and [Colors](./Color) can move.

- An animation starts from the value on screen when it is assigned. A spring also keeps the speed the property had.
- `a + 1` on an animated value raises an error. Use [`Animated.mix`](#mix).

## Functions

### `Animated.spring(to: value, options: { stiffness: number?, damping_ratio: number? }?) -> Animated` {#spring}

Moves toward `to` like a weight on a spring.

- `stiffness` sets how fast. Default 400.
- `damping_ratio` below 1 bounces, above 1 creeps in. Default 1.

```lua
window.box.position = Animated.spring(Point(100, 80), { stiffness = 300, damping_ratio = 0.7 })
```

### `Animated.tween(to: value, ms: number, easing: "linear" | "ease_in" | "ease_out" | "ease_in_out"?) -> Animated` {#tween}

Moves to `to` in `ms` milliseconds. `easing` defaults to `"ease_out"`.

- It doesn't keep the property's speed, so it suits fades and colours more than motion that may be interrupted.

```lua
window.box.opacity = Animated.tween(0.85, 220, "ease_in_out")
```

### `Animated.throttle(value: value | Animated, ms: number) -> Animated` {#throttle}

`value`, updated at most every `ms` milliseconds, and once more when it settles. For changes that cost something, such as the size sent to an app with [`window:request_size`](./Window#request_size).

```lua
local size = Animated.spring({ width = 900, height = 600 })
window:request_size(Animated.throttle(size, 50))
```

### `Animated.delay(value: value | Animated, ms: number) -> Animated` {#delay}

`value`, held still for `ms` milliseconds after it is assigned. A plain value doesn't wait.

```lua
other.box.opacity = Animated.delay(Animated.tween(1, 200), 120)
```

### `Animated.mix(a: value | Animated, b: value | Animated, t: number | Animated) -> Animated` {#mix}

`a` blended toward `b` by `t`: 0 is `a`, 1 is `b`, 2 goes past `b`. An animated `t` starts from 0.

```lua
local progress = Animated.spring(1)
window.box.position = Animated.mix(Point(0, 0), Point(400, 0), progress)
```

## Methods

### `animated() -> value` {#call}

Where it ends, as the type it animates: `output.area()` is a Rect, `drawable.left()` a number. Use it to lay out against where a window is going.

```lua
local going_to = window.box.position()
local room = math.max(drawable.left(), 3)
```

### `animated:now() -> value` {#now}

The value at the current frame.

```lua
local drawn_at = window.box.position:now()
```

### `animated:settled() -> boolean` {#settled}

Whether it has stopped moving.
