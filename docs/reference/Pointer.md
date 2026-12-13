# Class `Pointer`

A seat's pointer. Get one from [`seat.pointer`](./Seat#pointer) or the [`new_pointer`](./Input#new_pointer) event.

All pointer devices on a seat share one pointer. `new_pointer` fires again for every pointer after a reload, so one handler sets them all up:

```lua
wm.input:on("new_pointer", function(pointer)
	pointer.cursor.size = 32
end)
```

Moving a window with Super and the left button, with the pointer grabbed for the drag:

```lua
local drag

wm.input:on("pointer_button", function(event)
	if event.button ~= Button.Left then return end
	if event.pressed then
		local target = event.pointer:window_under()
		if not (event.modifiers.super and target) then return end
		event:prevent_default()
		drag = { window = target, pointer = event.pointer, start = event.pointer.position, from = target.box.position.target }
		event.pointer:grab()
		event.pointer.cursor.shape = "move"
	elseif drag then
		event:prevent_default()
		drag.pointer:ungrab()
		drag.pointer.cursor.shape = nil
		drag = nil
	end
end)

wm.input:on("pointer_move", function(event)
	if not drag then return end
	drag.window.box.position = drag.from + (event.position - drag.start)
end)
```

## Properties

### `pointer.cursor: Cursor` <Badge type="info" text="read only" /> {#cursor}

What this pointer shows on screen. Each pointer has its own.

### `pointer.seat: Seat?` <Badge type="info" text="read only" /> {#seat}

The seat this pointer belongs to.

- nil once the seat no longer has it.

### `pointer.position: Point` {#position}

Where the pointer is, in global coordinates. Fractions are kept. Assign a `Point` to move it, or an [`Animated`](./Animated) to move it a little every frame until the animation settles.

- Moving counts as a device move. [`pointer_move`](./Input#pointer_move) fires first and can prevent it, `delta` is the distance from the old position, an active [pointer lock](./PointerConstraint) keeps the pointer in place and a confinement clamps it. Assigning from a `pointer_move` handler fires `pointer_move` again, so guard against a loop.
- An animation starts from where the pointer is, and takes over the speed of the last one. It is stepped in the same per-frame update that draws [output areas](./Output#area), so a pointer and an area given the same spring at the same time stay in step on screen.
- A device move or another assignment replaces a running animation. A reload keeps it.
- Reading gives where the pointer is now, not where an animation is heading.

```lua
local target = wm.input:target_under(pointer.position)
pointer.position = output.area.target:center()
pointer.position = Animated.spring(window.box.position.target + Point(40, 40))
```

### `pointer.buttons: MouseButtonSet` <Badge type="info" text="read only" /> {#buttons}

The buttons held down now.

- A press is added before the [`pointer_button`](./Input#pointer_button) handlers run, and counts even when a handler prevents it. A release removes it the same way.
- Presses from [`pointer:press`](#press) count too.

```lua
local dragging = pointer.buttons:has(Button.Left)
local any_held = #pointer.buttons:to_list() > 0
```

### `pointer.grabbed: boolean` <Badge type="info" text="read only" /> {#grabbed}

Whether a [`pointer:grab`](#grab) is in place. An app's own grab, such as an open popup menu or a drag and drop, doesn't count.

## Methods

### `pointer:window_under() -> Window?` {#window_under}

The frontmost window drawn under the pointer.

- Skips hidden windows and windows with [`box.input`](./WindowBox#input) false.
- Skips the cut-away corners of a window with [`corner_radius`](./WindowBox#corner_radius), unless one of its popups is there.
- Ignores layers. [`wm.input:target_under`](./Input#target_under) finds both.
- nil while the [session is locked](./SessionLock).

### `pointer:press(button: MouseButton | integer) -> nil` {#press}

Presses a button as if the device had. `button` is a `Button.*` value or a Linux input code.

- Updates [`pointer.buttons`](#buttons), then fires [`pointer_button`](./Input#pointer_button). Unless a handler prevents it, the app under the pointer gets it, and a press focuses what was clicked.
- Release every button you press, or the app thinks it is still held. For a click there is [`pointer:click`](#click).

### `pointer:release(button: MouseButton | integer) -> nil` {#release}

Releases a button, as [`pointer:press`](#press) presses one.

### `pointer:click(button: MouseButton | integer) -> nil` {#click}

[`pointer:press`](#press) and then [`pointer:release`](#release).

```lua
pointer.position = window.box.position.target + Point(40, 40)
pointer:click(Button.Left)
```

### `pointer:scroll(horizontal: number, vertical: number, source: "wheel" | "finger" | "continuous" | nil) -> nil` {#scroll}

Scrolls as if the device had. Positive `vertical` scrolls down, positive `horizontal` scrolls right. [`pointer_scroll`](./Input#pointer_scroll) fires first and can prevent it.

- `"wheel"` (the default): amounts are wheel notches. A notch is 15 pixels. Fractions work.
- `"finger"`: amounts are pixels, as from a touchpad. A 0 on an axis tells the app scrolling stopped there, which ends kinetic scrolling.
- `"continuous"`: amounts are pixels, as from a trackball.

**Errors** for any other source.

```lua
pointer:scroll(0, 3)
pointer:scroll(0, -40, "finger")
```

### `pointer:gesture(kind: "swipe" | "pinch" | "hold", phase: "begin" | "update" | "end", options: table?) -> nil` {#gesture}

Sends one step of a touchpad gesture as if the device had. [`pointer_gesture`](./Input#pointer_gesture) fires for it. The app gets it unless a handler prevented the gesture's `"begin"`.

`options` may hold:

- `fingers`: default 0. Only `"begin"` reads it. Later steps keep the begin's count.
- `delta`: a Point, how far the fingers moved since the last step. Default 0,0.
- `scale`: for a pinch, the finger spread relative to the start. Default 1.
- `rotation`: for a pinch, degrees turned since the last step. Default 0.
- `cancelled`: for `"end"`, whether the gesture was called off. Default false.

::: warning Errors
Steps must come in order. It errors for a `"begin"` while a gesture is in progress, an `"update"` or `"end"` with none in progress, a kind other than the one in progress, an `"update"` for a hold, and an unknown kind or phase.
:::

```lua
pointer:gesture("swipe", "begin", { fingers = 3 })
pointer:gesture("swipe", "update", { delta = Point(40, 0) })
pointer:gesture("swipe", "end")
```

### `pointer:grab() -> nil` {#grab}

Takes the pointer away from apps, for compositor drags and overlays. The pointer leaves the app under it. No app gets motion, buttons, scrolling or gestures.

- The pointer still moves and the [input events](./Input#events) still fire.
- Lasts until [`pointer:ungrab`](#ungrab) or the next reload.

### `pointer:ungrab() -> nil` {#ungrab}

Ends a [`pointer:grab`](#grab). Whatever is under the pointer gets it back straight away, without waiting for a move.

- Does nothing when the pointer isn't grabbed.
