# Class `Animated`

A value that moves over time, made with the `Anim` functions and assigned to a window or drawable property that takes one.

This is how `test/arrange.lua` moves a window into its tile with a spring, and fades a window out when it closes:

```lua
local spring = { stiffness = 220, damping_ratio = 0.78 }

local function move_into(target, tile)
	target.box.position = Anim.spring(Point(tile.x, tile.y), spring)
	target.box.size = Anim.spring({ width = tile.width, height = tile.height }, spring)
	target:request_size({ width = tile.width, height = tile.height })
end

wm.windows:on("new_window", function(opened)
	opened:on("closed", function(closed)
		closed.box.opacity = Anim.tween(0, 160)
	end)
end)
```

## How values move

A property takes a plain value or an animated one. A plain value never moves. Values are numbers, Points, Sizes, Rects and colours (`"#rrggbb"` or `"#rrggbbaa"`). A table with `x` and `y` is a Point, one with `width` and `height` a Size, and one with all four a Rect. Colours blend in OKLab.

An animation starts when it is first assigned to a property. It starts from the value the property is drawn at in that moment, and a spring also keeps the speed the property was moving at, so interrupting one animation with another carries on smoothly. Assigning the same animated value to a second property does not restart it: both follow the one motion. Before it is assigned anywhere, an animated value reads as its target.

Hazel samples every value once per output frame, from the frame clock. `now()` and `settled()` read the same clock, so they give the same answer through a whole frame.

Animated values have no arithmetic: `a + 1` raises an error. Use `Anim.mix` to combine them.

## Functions

### `Anim.spring(to: value, options: { stiffness: number?, damping_ratio: number? }?) -> Animated` {#spring}

Moves toward `to` like a weight on a spring. `stiffness` (default 400) sets how fast; `damping_ratio` (default 1) sets how it arrives: 1 arrives without overshooting when it starts from rest, below 1 bounces, above 1 creeps in more slowly. Both must be above 0, and any other option raises an error.

`to` must be plain; an animated `to` raises an error. A spring counts as settled once it is within a thousandth of the distance it travelled and nearly still, and after 60 seconds in any case.

```lua
window.box.position = Anim.spring(Point(100, 80), { stiffness = 300, damping_ratio = 0.7 })
```

### `Anim.tween(to: value, ms: number, easing: "linear" | "ease_in" | "ease_out" | "ease_in_out"?) -> Animated` {#tween}

Moves to `to` in exactly `ms` milliseconds along an easing curve, `"ease_out"` by default. The eased curves are cubic. A tween starts from the property's drawn value but not its speed, so it suits fades and colours more than motion that may be interrupted.

`ms` must be 0 or more; 0 jumps straight to `to`. `to` must be plain.

```lua
window.box.opacity = Anim.tween(0.85, 220, "ease_in_out")
```

### `Anim.throttle(value: value | Animated, ms: number) -> Animated` {#throttle}

`value`, held still and updated at most every `ms` milliseconds while it moves, then once more when it settles so it ends on the exact target. Use it where every change costs something, such as the size sent to an app with `window:request_size`. A throttled plain value is just that value.

```lua
local size = Anim.spring({ width = 900, height = 600 })
window:request_size(Anim.throttle(size, 50))
```

### `Anim.delay(value: value | Animated, ms: number) -> Animated` {#delay}

`value`, held still for `ms` milliseconds after it is assigned, then started from where the property is with no speed. Only an animation waits: a plain value, or a tween of 0 ms, is at its target at once.

```lua
other.box.opacity = Anim.delay(Anim.tween(1, 200), 120)
```

### `Anim.mix(a: value | Animated, b: value | Animated, t: number | Animated) -> Animated` {#mix}

`a` blended toward `b` by `t`: 0 is `a`, 1 is `b`. `t` is not clamped, so 2 goes as far past `b` as `a` is behind it. `a` and `b` must be the same kind of value, or it raises an error.

When the mix is assigned, `a` and `b` start from the property like any animation, and an animated `t` starts from 0.

```lua
local progress = Anim.spring(1)
window.box.position = Anim.mix(Point(0, 0), Point(400, 0), progress)
```

## Methods

### `animated:now() -> value` {#now}

The value at the current frame. Before the animation is assigned to a property this is its target. A Rect comes back rounded to whole pixels, and a colour as `"#rrggbbaa"`.

```lua
local drawn_at = window.box.position:now()
```

### `animated:target() -> value` {#target}

Where it ends. For a mix, the mix of the targets of `a` and `b` by the target of `t`. Use it to lay out against where a window is going rather than where it is drawn.

### `animated:settled() -> boolean` {#settled}

True once it has stopped moving, and always true for a plain value or one not yet assigned.
