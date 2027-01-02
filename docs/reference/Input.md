# Class `Input`

Input devices, and keyboard, pointer and touch input from every seat, reached as `wm.input`.

A key binding is a `key` handler that checks the key and modifiers and calls `prevent_default()`:

```lua
wm.input:on("key", function(event)
	if wm.is_session_locked or event.shortcuts_inhibited then return end
	if event.raw_key == Key.Return and event.modifiers == Modifiers("super") then
		event:prevent_default()
		if event.pressed then Process.spawn("foot") end
	end
end)
```

## Properties

### `wm.input.devices: InputDeviceList` <Badge type="info" text="read only" /> {#devices}

Every input device. See [InputDevice](./InputDevice).

- Empty while the config first runs. Devices arrive afterwards through [`new_device`](#new_device).

### `wm.input.seats: SeatList` <Badge type="info" text="read only" /> {#seats}

Every seat, sorted by name. Devices start on `seat0`, and [`device:set_seat`](./InputDevice#set_seat) moves them.

- Empty while the config first runs.
- After a reload the seats are already there.

```lua
local seat = wm.input.seats:default()
local keyboard = seat and seat.keyboard
```

## Methods

### `wm.input:target_under(point: Point) -> Window | Layer | nil` {#target_under}

What would get pointer input at `point`, in global coordinates. Check `kind` to tell a window from a layer.

- Order: overlay and top layers, then windows, then bottom and background layers.
- Windows count where they are drawn. Windows with [`box.input`](./WindowBox#input) false and hidden windows are skipped.
- nil while the session is locked.

```lua
local under_pointer = wm.input:target_under(pointer.position:now())
if under_pointer and under_pointer.kind == "window" then
	under_pointer.box:raise()
end
```

## Events

Listen with `wm.input:on(name, fn)`, which returns a function that stops listening. Handlers run in the order they were added. One that raises an error is logged and the rest still run.

**Errors** for a name that isn't one of the events below.

### `"key" (event: KeyEvent)` {#key}

A key was pressed or released on any keyboard, before the focused app gets it. `event:prevent_default()` keeps it from the app.

- It also fires while the session is locked, when the key would go to the lock screen. Check `wm.is_session_locked` so bindings don't run behind it.
- Keys sent with [`keyboard:press`](./Keyboard#press) fire it before `keyboard:press` returns.
- Keys that produce `XF86Switch_VT_1` to `XF86Switch_VT_12` (Ctrl+Alt+F1 to F12 on most layouts) switch virtual terminal whatever the handlers do, unless they come from a [virtual keyboard](./InputDevice#virtual-devices).

```lua
wm.input:on("key", function(event)
	if event.pressed and event.raw_key == Key.F12 and event.modifiers == Modifiers("ctrl", "alt") then
		event:prevent_default()
		wm:screenshot("/tmp/hazel-screenshot.png")
	end
end)
```

### `"pointer_move" (event: PointerMoveEvent)` {#pointer_move}

The pointer moved, from a device or from assigning [`pointer.position`](./Pointer#position), before any app sees it. `event:prevent_default()` keeps the pointer where it was.

### `"pointer_button" (event: PointerButtonEvent)` {#pointer_button}

A pointer button was pressed or released, before the app gets it.

After the handlers, the app under the pointer gets the button. On a press Hazel then focuses what was clicked on the pointer's seat: a window, which is also raised, or a layer whose [`keyboard_interactivity`](./Layer#keyboard_interactivity) is `"on_demand"`.

- `event:prevent_default()` keeps the button from the app and skips the focus. Pointer bindings such as Super-drag go here, and focus the window themselves if they want it focused.
- Focus changes after the app has the click, so a click outside an open menu closes the menu and focuses what was clicked.

### `"pointer_scroll" (event: PointerScrollEvent)` {#pointer_scroll}

Scrolling from a device or from [`pointer:scroll`](./Pointer#scroll), before the app gets it. `event:prevent_default()` keeps it from the app.

### `"pointer_gesture" (event: PointerGestureEvent)` {#pointer_gesture}

A touchpad swipe, pinch or hold, once for each step.

- `event:prevent_default()` on `"begin"` keeps the whole gesture from the app. On later steps it does nothing.

### `"touch_down" (event: TouchEvent)` {#touch_down}

A finger landed on a touchscreen, before any app sees it. `event:prevent_default()` keeps the whole finger from the app.

After the handlers, the app under the finger gets it. If no other finger of the seat is on an app, Hazel also focuses what was touched, as it does for a click.

- A tap is not a click. It fires no `pointer_button` and moves no pointer.

### `"touch_move" (event: TouchEvent)` {#touch_move}

A finger that is down moved. `event:prevent_default()` keeps this movement from the app.

### `"touch_up" (event: TouchEvent)` {#touch_up}

A finger lifted.

### `"touch_cancel" (event: TouchEvent)` {#touch_cancel}

A finger is gone without lifting. See [TouchEvent](./TouchEvent#fingers).

### `"new_device" (device: InputDevice)` {#new_device}

A device was plugged in, or a program made a [virtual one](./InputDevice#virtual-devices). Set its layout, touchpad settings and seat here. To hear it being unplugged, listen for its [`removed`](./InputDevice#removed) event.

- Fires for the devices found at startup, just after the config has run.
- After a reload it fires once for every device, so the handler sets up all of them.
- The device starts from its defaults on `seat0` each time. Hazel applies the result once every handler has run, and changes only what differs. See [InputDevice](./InputDevice).

```lua
wm.input:on("new_device", function(device)
	if device.capabilities:has("keyboard") then device.keyboard_layout = "de" end
end)
```

### `"new_pointer" (pointer: Pointer)` {#new_pointer}

A seat got a pointer, when the first pointer device joins it.

- Fires for the pointers found at startup, just after the config has run.
- After a reload it fires once for every seat's pointer.

## Requests

Asks from an app. Listen for them with `wm.input:on(name, fn)` too.

### `"virtual_device_request" (request: VirtualDeviceRequest)` {#virtual_device_request}

A program such as `wtype`, an on-screen keyboard or `wayvnc` wants a keyboard or pointer of its own.

- Hazel makes it right away. A handler holds it back with `request:prevent_default()`, and answers with `request:allow()` or `request:refuse()`. See [VirtualDeviceRequest](./VirtualDeviceRequest).

### `"shortcuts_inhibit_request" (inhibitor: ShortcutsInhibitor)` {#shortcuts_inhibit_request}

An app such as a remote desktop viewer or a virtual machine wants the keys that would otherwise be the compositor's shortcuts.

- Nothing is granted until a handler calls `inhibitor:activate()`.
- Granting it sets [`event.shortcuts_inhibited`](./KeyEvent#shortcuts_inhibited) on key events. Key handlers still run and decide what to leave alone.

### `"pointer_constraint" (constraint: PointerConstraint)` {#pointer_constraint}

An app, usually a game, wants to lock the pointer in place or keep it inside an area.

- Hazel puts it in effect itself while the window has keyboard focus and the pointer is over it. A handler refuses with `constraint:prevent_default()`. See [PointerConstraint](./PointerConstraint).
