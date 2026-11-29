# Class `PointerMoveEvent`

What a [`pointer_move`](./Input#pointer_move) handler gets when a pointer moves, from a device or from [`pointer:move`](./Pointer#move). Handlers run before the client under the pointer sees the motion.

A glow in the top-left corner of the layout while the pointer is near it, the start of a hot corner:

```lua
local corner_glow = Drawable.rect({ left = 0, top = 0, width = 48, height = 48, radius = 24, fill = "#ffffff00" })
wm.drawables:add(corner_glow)
local was_near = false

wm.input:on("pointer_move", function(event)
	local near = event.position.x < 48 and event.position.y < 48
	if near == was_near then return end
	was_near = near
	corner_glow.fill = Anim.tween(near and "#ffffff40" or "#ffffff00", 150)
end)
```

## Properties

### `event.pointer: Pointer` <Badge type="info" text="read only" /> {#pointer}

The pointer that moved.

### `event.position: Point` <Badge type="info" text="read only" /> {#position}

Where the pointer is moving to, in global layout coordinates. `pointer:position()` still reads the old position while the handlers run.

When the client under the pointer has an active [pointer lock](./PointerConstraint), this is the old position, since the pointer will not move. With an active confinement it is already clamped to the confined area.

### `event.output_position: Point?` <Badge type="info" text="read only" /> {#output_position}

For a device that reports absolute positions, such as a tablet or the window Hazel runs in when nested, the position within the area the device is mapped to, before that area's offset in the layout is added. nil for a mouse or touchpad and for [`pointer:move`](./Pointer#move).

### `event.delta: Point` <Badge type="info" text="read only" /> {#delta}

How far the pointer moved since the last event, after pointer acceleration. For `pointer:move` it is the distance from the old position to the new one, and for an absolute device the distance between its last two positions.

### `event.delta_unaccel: Point` <Badge type="info" text="read only" /> {#delta_unaccel}

The same movement before pointer acceleration, as games want it. Equal to [`delta`](#delta) for `pointer:move` and for absolute devices.

### `event.modifiers: Modifiers` <Badge type="info" text="read only" /> {#modifiers}

The modifier keys held on the keyboard of the pointer's seat. All false when the seat has no keyboard.

## Methods

### `event:prevent_default() -> nil` {#prevent_default}

Keeps the move from happening. The pointer stays where it was and no client gets the motion. The other `pointer_move` handlers still run.
