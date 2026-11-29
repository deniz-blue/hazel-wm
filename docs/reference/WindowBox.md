# Class `WindowBox`

Where and how a window is drawn, read from [`window.box`](./Window#box).

Each field but `visible` takes a plain value or an [Animated](./Animated), and reads back as an Animated: the one assigned, or a settled one for a plain value. `:now()` is what is on screen this frame, `:target()` where it is going. A new assignment replaces a running animation and starts from where the old one had got to.

```lua
local drawn = window.box.position:now()
local going_to = window.box.position:target()
window.box.position = Anim.spring(going_to + Point(0, 40))
```

## Properties

### `box.position: Point | Animated` {#position}

The top-left corner of the window in global coordinates. Assigning moves the window itself to the target at once, and the drawn box follows as the value animates. Where the window itself is decides which outputs it is on, and is the box [`window.input = "target"`](./Window#input) uses.

Unassigned, it reads as where the window is. A new window starts at 0,0. The window itself moves to the target rounded to whole pixels.

```lua
window.box.position = Anim.spring(Point(200, 120), { stiffness = 300 })
```

A hidden window keeps its position, and assigning one while it is hidden sets where it comes back.

### `box.size: Size | Animated | nil` {#size}

The box the window is drawn in. The app's buffer is scaled to fit it, so a size that differs from [`window.size`](./Window#size) stretches or squeezes the window.

nil, the default, follows the size the app has committed and reads back as that size. Assigning nil goes back to that.

The drawn size does not tell the app anything. Animate the drawn size for a smooth resize and send the app the final size with [`window:request_size`](./Window#request_size), as `test/arrange.lua` does:

```lua
local size = { width = 640, height = 480 }
window.box.size = Anim.spring(size)
window:request_size(size)
```

### `box.opacity: number | Animated` {#opacity}

From 0 (invisible) to 1 (opaque), default 1. It also applies to the window's drawables. A window at 0 is still there and still takes input; hide it with [`visible`](#visible) to take it away.

```lua
window.box.opacity = Anim.tween(0.85, 200)
```

### `box.corner_radius: number | Animated | (number | Animated)[] | nil` {#corner_radius}

Rounds the corners of the drawn box, in logical pixels, like CSS `border-radius`. nil or 0 leaves the window square, which is the default.

- One value rounds every corner.
- A table of four is top-left, top-right, bottom-right, bottom-left. Any other count raises an error, and so does a negative value.
- Each corner is limited to half the shorter side.

It reads back as one Animated when every corner got the same value, otherwise a table of four, and nil when unset.

```lua
window.box.corner_radius = { 0, 0, 6, 6 }
```

The app's surface and its subsurfaces are cut to the rounded box, antialiased, and the cut follows the drawn box while it animates and while the window closes. The cut-away corners take no pointer input: clicks and hover there reach whatever is under the window, unless one of its popups is there. Input follows [`window.input`](./Window#input), rounded the same way.

Popups and drawables are not cut. A border drawable around the window matches it with `radius = window radius + border width`. Where two antialiased edges meet on the same curve, the background shows through a little, so a border in front of the window meets it without a seam when it reaches a pixel over the window's edge (`border_width = width + 1`).

### `box.visible: boolean` {#visible}

Whether the window is shown, true by default. It is a plain boolean and can't be animated; fade [`opacity`](#opacity) first for a smooth exit.

false takes the window off the screen:

- it is not drawn and takes no input;
- seats whose keyboard focus is on it lose it, and `seat:focus` on it does nothing;
- it gets no frame callbacks, unless a window drawable shows it (see [Drawable](./Drawable));
- wlr-foreign-toplevel reports it minimized.

It stays in `wm.windows`, after the visible ones, and keeps its position. `test/arrange.lua` minimizes windows this way:

```lua
window.box.visible = false
window.box.visible = true
```
