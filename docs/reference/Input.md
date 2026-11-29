# Class `Input`

Keyboard and pointer input from every seat, reached as `wm.input`.

Key bindings are a `key` handler that checks the key and the modifiers, and calls `prevent_default()` so the focused window never sees the keys it used. This one is cut down from `test/keys.lua`:

```lua
wm.input:on("key", function(event)
	if wm.is_session_locked or event.shortcuts_inhibited then return end
	if event.raw_key == Key.Return and event.modifiers.super and not event.modifiers.shift then
		event:prevent_default()
		if event.state == "Pressed" then Process.spawn("foot") end
	end
end)
```

## Properties

### `wm.input.seats: SeatList` <Badge type="info" text="read only" /> {#seats}

Every seat, sorted by name. Hazel puts every input device on one seat, `seat0`, which is made when the first device appears.

The config runs before Hazel has read any input device, so on a fresh start this list is empty while the config runs, and the devices arrive afterwards through [`new_keyboard`](#new_keyboard) and [`new_pointer`](#new_pointer). After a reload the seat is already there.

```lua
local first_seat = wm.input.seats:get(1)
local keyboard_of_first_seat = first_seat and first_seat:keyboard()
```

## Methods

### `wm.input:target_under(point: Point) -> Window | Layer | nil` {#target_under}

What would get pointer input at `point`, in global coordinates. Overlay and top layers come first, then windows, then bottom and background layers, the same order the pointer uses. Windows are matched by their [`input`](./Window#input) box, so a window whose `input` is nil is never found.

While the session is locked, only lock surfaces take input, and the result is nil.

```lua
local under_pointer = wm.input:target_under(pointer:position())
if under_pointer and under_pointer.kind == "window" then
	under_pointer:raise()
end
```

## Events

Listen with `wm.input:on(name, fn)`. It returns a function that stops listening. Handlers run in the order they were added, and one that raises an error is logged while the rest still run.

### `"key" (event: KeyEvent)` {#key}

A key was pressed or released on any keyboard. Handlers run before the focused client gets the key, and `event:prevent_default()` keeps it from that client.

It also fires while the session is locked or locking, and then the key would go to the lock screen. Check `wm.is_session_locked` so bindings don't run behind it. `prevent_default()` would keep the key from the lock screen too.

Keys sent with [`keyboard:key`](./Keyboard#key) fire it as well, before `keyboard:key` returns.

```lua
wm.input:on("key", function(event)
	if event.state == "Pressed" and event.raw_key == Key.F12 and event.modifiers.ctrl and event.modifiers.alt then
		event:prevent_default()
		wm:screenshot("/tmp/hazel-screenshot.png")
	end
end)
```

### `"pointer_move" (event: PointerMoveEvent)` {#pointer_move}

The pointer moved, from a device or from [`pointer:move`](./Pointer). Handlers run before the move reaches any client, and `event:prevent_default()` keeps the pointer where it was.

When a client has locked the pointer, `event.position` is the position it is held at. When it is confined, the position is already clamped to the confining region.

### `"pointer_button" (event: PointerButtonEvent)` {#pointer_button}

A pointer button was pressed or released. Handlers run before the client gets it, and `event:prevent_default()` keeps it from the client, so this is where pointer bindings such as super-drag go.

### `"pointer_button_forwarded" (event: PointerButtonEvent)` {#pointer_button_forwarded}

A button event after it was delivered to the client. It does not fire for a button that a `pointer_button` handler stopped with `prevent_default()`. Use it to react to clicks without taking them, such as focusing the window that was clicked.

```lua
wm.input:on("pointer_button_forwarded", function(event)
	if event.state ~= "Pressed" then return end
	local clicked = event.pointer:window_under()
	if clicked then seat:focus(clicked) end
end)
```

### `"pointer_scroll" (event: PointerScrollEvent)` {#pointer_scroll}

Scrolling from a device or from [`pointer:scroll`](./Pointer). Handlers run before the client gets it, and `event:prevent_default()` keeps it from the client.

### `"pointer_gesture" (event: PointerGestureEvent)` {#pointer_gesture}

A touchpad swipe, pinch or hold, once for each of its phases. Calling `event:prevent_default()` on the `"begin"` phase keeps the whole gesture from the client. The later phases follow what happened to the begin, so calling it on them changes nothing.

### `"new_keyboard" (keyboard: Keyboard)` {#new_keyboard}

A keyboard device was added. The seat's keyboard is made again with the default layout each time, so a layout set earlier is lost. Set it again here (see the example on [Keyboard](./Keyboard)). The repeat rate and delay are kept.

The keyboards found at startup fire it too, just after the config has run. After a reload it does not fire for keyboards that are already there, so set those up directly as well.

### `"new_pointer" (pointer: Pointer)` {#new_pointer}

A pointer device was added. Like `new_keyboard`, it fires for the pointers found at startup, after the config has run, and not again for them after a reload.

## Requests

These are asks from a client. Listen for them the same way, with `wm.input:on(name, fn)`.

### `"shortcuts_inhibit_request" (inhibitor: ShortcutsInhibitor)` {#shortcuts_inhibit_request}

A client asked to get the keys that would otherwise be the compositor's shortcuts, as a remote desktop viewer or a virtual machine does. Nothing is granted unless a handler calls `inhibitor:activate()`.

Hazel doesn't skip any handler while an inhibitor is active. It sets [`event.shortcuts_inhibited`](./KeyEvent#shortcuts_inhibited) on key events, and key handlers decide what to leave alone. An active inhibitor counts for the whole seat, whichever window is focused, so see [ShortcutsInhibitor](./ShortcutsInhibitor) for granting it only while its window has focus.

### `"pointer_constraint" (constraint: PointerConstraint)` {#pointer_constraint}

A client asked to lock the pointer in place or confine it to a region, as games do. See [PointerConstraint](./PointerConstraint) for granting it.
