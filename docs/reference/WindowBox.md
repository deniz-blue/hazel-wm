# Class `WindowBox`

Where and how a window is drawn and stacked, read from [`window.box`](./Window#box).

`position`, `size`, `area`, `opacity` and `corner_radius` read back as an [Animated](./Animated), even when given a plain value.

```lua
local going_to = window.box.position.target
window.box.position = Animated.spring(going_to + Point(0, 40))
```

## Properties

### `box.position: Point | Animated` {#position}

The window's top-left corner in global coordinates.

- Default: 0,0 for a new window.
- A hidden window keeps its position. Assigning one while hidden sets where it comes back.

```lua
window.box.position = Animated.spring(Point(200, 120), { stiffness = 300 })
```

### `box.size: Size | Animated | nil` {#size}

The size the window is drawn at. The window's content is scaled to fill it.

- nil (the default): the size the app drew, the same as [`window.size`](./Window#size).
- The app is not told about this size. Pair it with [`window:request_size`](./Window#request_size) for a smooth resize:

```lua
local size = { width = 640, height = 480 }
window.box.size = Animated.spring(size)
window:request_size(size)
```

### `box.area: Rect | Animated` {#area}

[`position`](#position) and [`size`](#size) together, as one Rect.

- Setting it sets both, with one animation for the two. A table with `x`, `y`, `width` and `height` works too.
- Like `size`, it doesn't tell the app. [`window:request_size()`](./Window#request_size) with no argument asks the app for the size the box is heading to.
- When position and size were set apart, reading joins them: `:now()` is the drawn rect, `.target` is both targets, and `:settled()` is true once both have settled.
- With `size` at nil, the size part is the size the app drew.

```lua
window.box.area = Animated.spring(output:usable_area():inset(8))
window:request_size()
```

### `box.opacity: number | Animated` {#opacity}

How opaque the window and its drawables are, from 0 to 1.

- Default: 1.
- At 0 the window still takes input. Set [`visible`](#visible) to false to remove it.

```lua
window.box.opacity = Animated.tween(0.85, 200)
```

### `box.corner_radius: number | Animated | (number | Animated)[] | nil` {#corner_radius}

Rounds the window's corners, in logical pixels, like CSS `border-radius`.

- One value rounds every corner. A table of four is top-left, top-right, bottom-right, bottom-left.
- Default: nil, square corners. 0 is the same.
- Each corner is at most half the shorter side.
- Reads back as one Animated when all four are the same, otherwise a table of four.
- Clicks on a cut-away corner go to whatever is under it.
- Popups and drawables keep square corners. A border drawable matches with `radius = corner radius + border width`.

**Errors** for a table that doesn't have four values, and for a negative radius.

```lua
window.box.corner_radius = { 0, 0, 6, 6 }
```

### `box.visible: boolean` {#visible}

Whether the window is on screen. It can't be animated, so fade [`opacity`](#opacity) first for a smooth exit.

- Default: true.
- A hidden window takes no input and can't have keyboard focus. Seats focused on it lose focus.
- It stays in [`wm.windows`](./WindowList), after the visible ones.
- Taskbars see it as minimized.

```lua
window.box.visible = false
```

### `box.z: integer` {#z}

The window's stacking level. A higher z is drawn in front and gets pointer input first.

- Default: 0.
- Windows with the same z keep the order they were raised in.
- z only orders windows among themselves. Overlay [layers](./Layer) are always in front. Top layers are in front of every window that isn't fullscreen.

```lua
window.box.z = 1
```

### `box.input: boolean` {#input}

Whether the window takes pointer input. False makes it click-through: clicks reach whatever is under it.

- Default: true.
- A hidden window takes no input whatever this says.

```lua
window.box.input = false
```

### `box.blur_radius: number | Animated | nil` {#blur_radius}

How far the blur behind this window reaches, in logical pixels, from 0 to 192.

- nil (the default): [`wm.blur_radius`](./Wm#blur_radius). Reads back as nil.
- 0 turns blur off for this window alone.
- Setting a number or an animation from nil starts from the radius the window is drawing now.
- Setting nil after a number springs back to `wm.blur_radius`, then follows it.
- Otherwise reads back as an [Animated](./Animated).

**Errors** for a radius, or an animation that ends, outside 0 to 192.

```lua
if window.app_id == "kitty" then window.box.blur_radius = Animated.tween(48, 200) end
```

### `box.blur: boolean` {#blur}

Whether the whole window is blurred behind, even when the app never asks for blur.

- Default: false: only what the app asks for is blurred.
- The blur follows the window's [`corner_radius`](#corner_radius) and its [`blur_radius`](#blur_radius).
- It only shows through where the app draws see-through.

```lua
window.box.blur = true
```

## Methods

### `box:raise() -> nil` {#raise}

Puts the window in front of every other window with the same [`z`](#z). It does not change z or focus.

```lua
window.box:raise()
```
