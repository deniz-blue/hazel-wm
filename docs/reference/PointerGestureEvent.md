# Class `PointerGestureEvent`

What a [`pointer_gesture`](./Input#pointer_gesture) handler gets for each step of a touchpad gesture, from a device or from [`pointer:gesture`](./Pointer#gesture). A gesture is a `"begin"`, any number of `"update"`s, and an `"end"`, all of the same [`kind`](#kind).

Pinching to zoom, cut down from `test/map.lua`. The begin is prevented so the app under the pointer gets none of the gesture, and `scale` is measured from the start:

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

A swipe moves fingers together, a pinch moves them apart or together and can turn them, and a hold is fingers resting on the touchpad without moving.

### `event.phase: "begin" | "update" | "end"` <Badge type="info" text="read only" /> {#phase}

Which step of the gesture this is. A hold has no updates.

### `event.fingers: number` <Badge type="info" text="read only" /> {#fingers}

How many fingers. The updates and the end carry the count from the begin.

### `event.delta: Point` <Badge type="info" text="read only" /> {#delta}

How far the fingers' centre moved since the last step, for swipe and pinch updates. (0, 0) on a begin, an end and a hold.

### `event.scale: number` <Badge type="info" text="read only" /> {#scale}

For a pinch update, the distance between the fingers relative to where the pinch began: 2 is twice as far apart, 0.5 half. 1 on the other steps and kinds.

### `event.rotation: number` <Badge type="info" text="read only" /> {#rotation}

For a pinch update, how many degrees the fingers turned since the last step, clockwise. 0 on the other steps and kinds.

### `event.cancelled: boolean` <Badge type="info" text="read only" /> {#cancelled}

On an end, true when the gesture was called off rather than finished, for example because a finger was added or lifted part way. False on the other steps.

### `event.modifiers: Modifiers` <Badge type="info" text="read only" /> {#modifiers}

The modifier keys held on the keyboard of the pointer's seat. All false when the seat has no keyboard.

## Methods

### `event:prevent_default() -> nil` {#prevent_default}

On a begin, keeps the whole gesture from the client: the begin, its updates and its end. On an update or an end it does nothing; whether the client gets those was decided at the begin.
