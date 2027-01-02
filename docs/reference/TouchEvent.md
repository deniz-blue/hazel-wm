# Class `TouchEvent`

A finger on a touchscreen going down, moving, lifting or being taken away. [`wm.input`](./Input#touch_down) handlers get it before the app under the finger, as `touch_down`, `touch_move`, `touch_up` and `touch_cancel`. [Drawables](./Drawable#on) get the same four, first.

Touch is separate from the pointer: a tap fires no `pointer_button` and moves no pointer.

A swipe in from the left edge of a screen that opens a launcher:

```lua
local swipes = {}

wm.input:on("touch_down", function(event)
	if wm.is_session_locked or event.output_position.x > 20 then return end
	swipes[event.finger] = event.output_position.x
	event:prevent_default()
end)

wm.input:on("touch_up", function(event)
	local from = swipes[event.finger]
	swipes[event.finger] = nil
	if from and event.output_position.x - from > 200 then Process.spawn("fuzzel") end
end)

wm.input:on("touch_cancel", function(event) swipes[event.finger] = nil end)
```

## Fingers {#fingers}

- A finger is a `touch_down`, any number of `touch_move`, and then a `touch_up` or a `touch_cancel`.
- `touch_cancel` comes when a finger is gone without lifting: the screen calls it off, as for a resting palm, the screen is unplugged or moved to another seat, the session locks, or you switch virtual terminal. All the fingers on a seat are cancelled together.
- The events fire while the session is locked too, when the finger goes to the lock screen. Check [`wm.is_session_locked`](./Wm#is_session_locked) before acting on one.
- When Hazel moves or resizes a window with a finger, the app is told that its touches are cancelled. Handlers here keep getting `touch_move` and `touch_up` for them.

## Properties

### `event.finger: integer` <Badge type="info" text="read only" /> {#finger}

Which finger. The same from `touch_down` to `touch_up` or `touch_cancel`, and never used again, so a table can be keyed on it.

### `event.position: Point` <Badge type="info" text="read only" /> {#position}

Where the finger is, in global coordinates. On `touch_up` and `touch_cancel`, where it last was.

### `event.output_position: Point` <Badge type="info" text="read only" /> {#output_position}

The position within the touchscreen's output. It differs from [`position`](#position) once the output is panned, zoomed or not at 0,0. See [`device.output`](./InputDevice#output) for which output that is.

### `event.time: integer` <Badge type="info" text="read only" /> {#time}

When it happened, in milliseconds on the system's monotonic clock.

### `event.seat: Seat` <Badge type="info" text="read only" /> {#seat}

The seat of the touchscreen.

### `event.device: InputDevice?` <Badge type="info" text="read only" /> {#device}

The touchscreen.

- nil once it is unplugged, which includes the `touch_cancel` that unplugging causes.

### `event.modifiers: Modifiers` <Badge type="info" text="read only" /> {#modifiers}

The modifiers on the keyboard of the seat.

- All false when the seat has no keyboard.

### `event.locks: LockKeys` <Badge type="info" text="read only" /> {#locks}

Whether Caps Lock and Num Lock are on. See [LockKeys](./LockKeys).

## Methods

### `event:prevent_default() -> nil` {#prevent_default}

What it does depends on the event. Later handlers still run.

- On `touch_down`: the app never hears of this finger, neither its movements nor its lift, and Hazel doesn't focus what was touched.
- On `touch_move`: the app doesn't get this movement, and a window being dragged by this finger doesn't follow it.
- On `touch_up` and `touch_cancel`: nothing, because an app left with a finger that never lifts is stuck.
