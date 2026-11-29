# Class `Pointer`

A seat's pointer: where it is, which buttons are down, and a way to send it synthetic input or keep it away from clients.

Get one from `seat:pointer()` or the [`new_pointer`](./Input#new_pointer) event. That event fires when a seat first gets a pointer and does not fire again after a reload, so a config that sets something up per pointer does both:

```lua
local function set_up_pointer(pointer)
	pointer.cursor.size = 32
end

for _, seat in ipairs(wm.input.seats:all()) do
	local seat_pointer = seat:pointer()
	if seat_pointer then set_up_pointer(seat_pointer) end
end
wm.input:on("new_pointer", set_up_pointer)
```

Moving a window with Super and the left button, cut down from `test/windower.lua`. The press starts the drag and grabs the pointer so the app under it sees nothing, each move places the window, and the release lets go:

```lua
local drag

wm.input:on("pointer_button", function(event)
	if event.button ~= Button.Left then return end
	if event.state == "Pressed" then
		local target = event.pointer:window_under()
		if not (event.modifiers.super and target) then return end
		event:prevent_default()
		drag = { window = target, pointer = event.pointer, start = event.pointer:position(), from = target.box.position:target() }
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
	local offset = event.position - drag.start
	drag.window.box.position = drag.from + Point(math.floor(offset.x), math.floor(offset.y))
end)
```

## Properties

### `pointer.cursor: Cursor` <Badge type="info" text="read only" /> {#cursor}

What this pointer shows on screen: its shape, size, theme and drawables. Each pointer has its own.

## Methods

### `pointer:seat() -> Seat?` {#seat}

The seat this pointer belongs to, or nil when no seat has it any more.

### `pointer:position() -> Point` {#position}

Where the pointer is, in the global layout coordinates windows and outputs use. The values can be fractional, since a device can move it by less than a pixel.

```lua
local here = pointer:position()
local target = wm.input:target_under(here)
```

### `pointer:buttons() -> integer[]` {#buttons}

The buttons held down, as Linux input codes (272 is the left button), in the order they were pressed. A press is added before the [`pointer_button`](./Input#pointer_button) handlers run, and stays added even when a handler prevents it from reaching the client; a release removes it the same way. Presses made with [`pointer:button`](#button) count too.

```lua
local held = #pointer:buttons() > 0
```

### `pointer:window_under() -> Window?` {#window_under}

The topmost window under the pointer, judged by each window's [`input`](./Window#input) box rather than where it is drawn. Hidden windows and windows whose `input` is nil are skipped, and so are the rounded-off corners of a window with [`corner_radius`](./WindowBox) unless one of its popups is there. Layers are not counted: [`wm.input:target_under`](./Input#target_under) finds windows and layers both.

### `pointer:move(point: Point) -> nil` {#move}

Moves the pointer to `point` as if the device had moved it there. It fires [`pointer_move`](./Input#pointer_move) with a `delta` from the old position, so a handler can still prevent it, and the client under the new position gets the motion. An active pointer lock on the surface under the pointer keeps it where it is, and a confinement clamps it to the confined area.

Calling it from a `pointer_move` handler fires `pointer_move` again, so guard against moving in a loop.

```lua
pointer:move(output:area():center())
```

### `pointer:button(button: MouseButton, state: "pressed" | "released") -> nil` {#button}

Presses or releases a button as if the device had. `button` is a `Button.*` value or a Linux input code, and `state` may also be `"Pressed"` or `"Released"`; anything else is an error.

It goes through the same path as a real click: [`pointer:buttons`](#buttons) is updated, [`pointer_button`](./Input#pointer_button) fires, and unless a handler prevents it the client under the pointer gets it and [`pointer_button_forwarded`](./Input#pointer_button_forwarded) fires. Release every button you press, or the client keeps thinking it is held.

```lua
pointer:move(window.box.position:target() + Point(40, 40))
pointer:button(Button.Left, "pressed")
pointer:button(Button.Left, "released")
```

### `pointer:scroll(horizontal: number, vertical: number, source: "wheel" | "finger" | "continuous" | nil) -> nil` {#scroll}

Scrolls as if the device had. Positive `vertical` scrolls down and positive `horizontal` scrolls right. [`pointer_scroll`](./Input#pointer_scroll) fires first and can prevent it.

- `"wheel"`, the default: the amounts are wheel notches. Each notch is 15 pixels for the client, and it gets the high-resolution wheel value as well, so `0.5` is half a notch.
- `"finger"`: the amounts are pixels, as from a touchpad. A 0 on an axis tells the client that scrolling on that axis stopped, which ends kinetic scrolling.
- `"continuous"`: the amounts are pixels, as from a trackball or a scroll button held down.

Any other source is an error.

```lua
pointer:scroll(0, 3)
pointer:scroll(0, -40, "finger")
```

### `pointer:gesture(kind: "swipe" | "pinch" | "hold", phase: "begin" | "update" | "end", options: table?) -> nil` {#gesture}

Sends one step of a touchpad gesture as if the device had. [`pointer_gesture`](./Input#pointer_gesture) fires for it, and the client gets it unless a handler prevented the gesture's `"begin"`.

`options` may hold:

- `fingers`: how many fingers, default 0. Only `"begin"` reads it; the later steps keep the begin's count.
- `delta`: a `Point`, how far the fingers moved since the last step, default (0, 0).
- `scale`: for a pinch, the distance between the fingers relative to the start, default 1.
- `rotation`: for a pinch, degrees turned since the last step, default 0.
- `cancelled`: for `"end"`, whether the gesture was called off, default false.

The steps must come in order, and anything else is an error: `"begin"` while a gesture is in progress, `"update"` or `"end"` without one, a different kind from the one in progress, or an `"update"` for a hold, which has none.

```lua
pointer:gesture("swipe", "begin", { fingers = 3 })
pointer:gesture("swipe", "update", { delta = Point(40, 0) })
pointer:gesture("swipe", "end")
```

### `pointer:grab() -> nil` {#grab}

Takes the pointer away from clients. While it is grabbed, no client has pointer focus: the app that had it gets a leave, and no app gets motion, buttons, scrolling or gestures. The pointer still moves and the [input events](./Input#events) still fire, so Lua sees everything. Use it for compositor drags and overlays, so the app under the pointer does not react to them.

A grab lasts until [`pointer:ungrab`](#ungrab) or the next reload, which lets go of every grab.

### `pointer:ungrab() -> nil` {#ungrab}

Ends a [`pointer:grab`](#grab). The surface under the pointer gets pointer focus again straight away, without waiting for the pointer to move. Does nothing when the pointer is not grabbed.

### `pointer:grabbed() -> boolean` {#grabbed}

True while a [`pointer:grab`](#grab) is in place. A client's own grab, such as an open popup menu or a drag and drop, does not count.

```lua
if not pointer:grabbed() then pointer:grab() end
pointer:ungrab()
```
