# Class `PointerMoveEvent`

A pointer movement, from a device or from assigning [`pointer.position`](./Pointer#position), passed to [`pointer_move`](./Input#pointer_move) handlers before the app under the pointer sees it. [Drawables](./Drawable#on) get it too, as `pointer_enter`, `pointer_leave` and `pointer_move`.

A glow in the top-left corner while the pointer is near it, the start of a hot corner:

```lua
local corner_glow = DrawableRect({ left = 0, top = 0, width = 48, height = 48, radius = 24, color = "#ffffff00" })
wm.drawables:add(corner_glow)
local was_near = false

wm.input:on("pointer_move", function(event)
	local near = event.position.x < 48 and event.position.y < 48
	if near == was_near then return end
	was_near = near
	corner_glow.color = Animated.tween(near and "#ffffff40" or "#ffffff00", 150)
end)
```

## Properties

### `event.pointer: Pointer` <Badge type="info" text="read only" /> {#pointer}

The pointer that moved.

### `event.position: Point` <Badge type="info" text="read only" /> {#position}

Where the pointer is moving to, in global coordinates. While handlers run for a device move or a Point assignment, `pointer.position:now()` still gives the old position. For a step of an animation it already gives the new one, and `event.position - event.delta` is the old one.

- Under an active [pointer lock](./PointerConstraint) it is the old position, since the pointer won't move.
- Under an active confinement it is already clamped to the area.

### `event.output_position: Point?` <Badge type="info" text="read only" /> {#output_position}

For a device with absolute positions, such as a tablet or the window Hazel runs in when nested: the position within the output it is mapped to.

- A [virtual pointer](./InputDevice#virtual-devices) that gives absolute positions and named an output has it too.
- nil for a mouse, a touchpad, a virtual pointer that named no output, and a [`pointer.position`](./Pointer#position) assignment.

### `event.delta: Point` <Badge type="info" text="read only" /> {#delta}

How far the pointer moved since the last event, after pointer acceleration.

- On an output whose [`area`](./Output#area) is zoomed, [`position`](#position) moves by this divided by the zoom, so the pointer keeps its speed on the screen.
- For a `pointer.position` assignment or animation, the distance from the old position to the new one.
- For an absolute device, the distance between its last two positions.
- For a virtual pointer's absolute move, the distance from the old position to the new one.

### `event.delta_unaccel: Point` <Badge type="info" text="read only" /> {#delta_unaccel}

The same movement before acceleration, as games want it.

- Same as [`delta`](#delta) for `pointer.position` and absolute devices.

### `event.device: InputDevice?` <Badge type="info" text="read only" /> {#device}

The [device](./InputDevice) that moved the pointer.

- nil for events made from Lua by assigning [`pointer.position`](./Pointer#position), and once the device is unplugged.

### `event.modifiers: Modifiers` <Badge type="info" text="read only" /> {#modifiers}

The modifiers on the keyboard of the pointer's seat.

- All false when the seat has no keyboard.

### `event.locks: LockKeys` <Badge type="info" text="read only" /> {#locks}

Whether Caps Lock and Num Lock are on. See [LockKeys](./LockKeys).

## Methods

### `event:prevent_default() -> nil` {#prevent_default}

Keeps the pointer where it was. No app gets the motion. Later `pointer_move` handlers still run.
