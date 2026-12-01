# Class `PointerGestureEvent`

One step of a touchpad gesture, from a device or from [`pointer:gesture`](./Pointer#gesture), passed to [`pointer_gesture`](./Input#pointer_gesture) handlers. A gesture is a `"begin"`, any number of `"update"`s, and an `"end"`, all of the same [`kind`](#kind).

Pinching to zoom with Super held:

```lua
local zoom = 1
local zoom_at_start

wm.input:on("pointer_gesture", function(event)
	if event.kind ~= "pinch" or not event.modifiers.super then return end
	event:prevent_default()
	if event.phase == "begin" then
		zoom_at_start = zoom
	elseif event.phase == "update" and zoom_at_start then
		zoom = zoom_at_start * event.scale
	else
		zoom_at_start = nil
	end
end)
```

## Properties

### `event.pointer: Pointer` <Badge type="info" text="read only" /> {#pointer}

The pointer whose device made the gesture.

### `event.kind: "swipe" | "pinch" | "hold"` <Badge type="info" text="read only" /> {#kind}

A swipe moves the fingers together. A pinch spreads or closes them and can turn them. A hold is fingers resting without moving.

### `event.phase: "begin" | "update" | "end"` <Badge type="info" text="read only" /> {#phase}

Which step this is.

- A hold has no updates.

### `event.fingers: number` <Badge type="info" text="read only" /> {#fingers}

How many fingers. Updates and the end carry the begin's count.

### `event.delta: Point` <Badge type="info" text="read only" /> {#delta}

How far the fingers' centre moved since the last step.

- 0,0 on a begin, an end and a hold.

### `event.scale: number` <Badge type="info" text="read only" /> {#scale}

For a pinch update, the finger spread relative to the begin: 2 is twice as far apart, 0.5 half.

- 1 on other steps and kinds.

### `event.rotation: number` <Badge type="info" text="read only" /> {#rotation}

For a pinch update, degrees the fingers turned clockwise since the last step.

- 0 on other steps and kinds.

### `event.cancelled: boolean` <Badge type="info" text="read only" /> {#cancelled}

On an end, whether the gesture was called off rather than finished, for example because a finger was added or lifted part way.

- False on other steps.

### `event.device: InputDevice?` <Badge type="info" text="read only" /> {#device}

The [device](./InputDevice) the fingers are on.

- nil for events made from Lua with [`pointer:gesture`](./Pointer#gesture), and once the device is unplugged.

### `event.modifiers: Modifiers` <Badge type="info" text="read only" /> {#modifiers}

The modifiers on the keyboard of the pointer's seat.

- All false when the seat has no keyboard.

### `event.locks: LockKeys` <Badge type="info" text="read only" /> {#locks}

Whether Caps Lock and Num Lock are on. See [LockKeys](./LockKeys).

## Methods

### `event:prevent_default() -> nil` {#prevent_default}

On a begin, keeps the whole gesture from the app: the begin, its updates and its end.

- Does nothing on an update or an end.
