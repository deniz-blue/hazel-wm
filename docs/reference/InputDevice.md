# Class `InputDevice` <Badge type="tip" text="storable in data" />

One keyboard, mouse, touchpad or other device. Get one from [`wm.input.devices`](./Input#devices), the [`new_device`](./Input#new_device) event, or `event.device` on key, pointer and touch events.

Implements: <ReferenceIcon page="DataOwner" /> [`DataOwner`](./DataOwner).

Set devices up in `new_device`:

```lua
wm.input:on("new_device", function(device)
	if device.capabilities:has("keyboard") then device.keyboard_layout = "tr" end
	if device.capabilities:has("touchpad") then
		device.tap_to_click = true
		device.natural_scroll = true
	end
	if device.name == "Logitech G502 HERO" then device:set_seat("gaming") end
end)
```

Each time the config loads, every device starts from the defaults on `seat0` (a [virtual one](#virtual-devices) on the seat its program named) and `new_device` runs for it. Hazel then changes only what differs from how the device already is.

- Delete a line and save, and that setting goes back to its default.
- Saving without a change to the result touches nothing. No seat is remade and no window loses focus.
- A value set outside `new_device` applies at once and lasts until the next reload or until the device is plugged in again.

A setting the device doesn't have reads as nil.

**Errors** when setting one the device doesn't have, and when reading or setting anything but [`id`](#id) and [`data`](./DataOwner#data) once the device is unplugged. [`removed`](#removed) handlers can still read it.

## Virtual devices

Programs can add keyboards and pointers of their own, through `zwp_virtual_keyboard_manager_v1` and `zwlr_virtual_pointer_manager_v1`: `wtype`, on-screen keyboards, `wayvnc`, KDE Connect. Each is a device like any other, with [`created_by`](#created_by) set. [`virtual_device_request`](./Input#virtual_device_request) decides whether it is made.

- Its keys, motion, buttons and scrolling go through the same [events](./Input#events) as a plugged in device's. Your bindings work from `wtype`, and a handler can prevent what a device does.
- It starts on the seat the program named.
- It is removed when the program destroys it or disconnects. Keys and buttons it still holds are released first.
- A virtual keyboard brings its own keymap. Its keys are read with that keymap, by handlers and by the focused app.
- Its [`keyboard_layout`](#keyboard_layout) and repeat settings change neither how its keys are read nor a seat that already has a keyboard.
- Its keys go to the focused app without passing through an input method.
- Its keys never switch virtual terminal. Ctrl+Alt+F2 from `wtype` reaches handlers and the focused app like any other key.
- When it only changes which modifiers are held, the app is told at once and no event fires.
- Modifiers it holds count on the seat's [keyboard](./Keyboard#modifiers) and on pointer events, so a Super-drag works from a remote desktop.
- An input method that passes keys on through a virtual keyboard makes `key` handlers see a key you didn't prevent twice: from your keyboard, then from its.

## Properties

### `device.id: integer` <Badge type="info" text="read only" /> {#id}

A number unique to the device for the whole session, never reused.

- A device plugged in again gets a new one.

### `device.name: string` <Badge type="info" text="read only" /> {#name}

The name the device reports, such as `"Logitech G502 HERO"`. Two devices of the same model have the same name.

- Virtual devices come without one, so Hazel names them after [`created_by`](#created_by): `"wtype virtual keyboard"`, `"wayvnc virtual pointer"`. Two from one program share the name.

### `device.created_by: string?` <Badge type="info" text="read only" /> {#created_by}

The program that made a [virtual device](#virtual-devices), by process name.

- nil for hardware.
- Linux keeps at most 15 characters of it. `"unknown"` when it can't be read.
- A program can name its process anything, so this isn't proof of who it is.

### `device.capabilities: InputCapabilities` <Badge type="info" text="read only" /> {#capabilities}

What kind of device it is. See [InputCapabilities](./InputCapabilities).

### `device.keyboard_layout: string?` {#keyboard_layout}

The xkb layout of this keyboard, with the names `setxkbmap` takes, such as `"us"` or `"de"`. A comma list such as `"us,ru"` loads several.

- Default: `XKB_DEFAULT_LAYOUT` from Hazel's environment, or `"us"`.
- Reads back the name it was set to.
- Keyboards on one seat share one [Keyboard](./Keyboard), but each key is read with the layout of the device it came from.
- nil for a device that isn't a keyboard.

**Errors** for a name xkb can't load. The layout stays as it was.

### `device.key_repeat_rate: integer?` {#key_repeat_rate}

How many times a second a held key repeats on this keyboard.

- Default: 25. 0 turns repeat off.
- nil for a device that isn't a keyboard.

**Errors** for a negative value.

### `device.key_repeat_delay: integer?` {#key_repeat_delay}

How many milliseconds a key is held before it starts repeating.

- Default: 200.
- nil for a device that isn't a keyboard.

**Errors** for a negative value.

### `device.tap_to_click: boolean?` {#tap_to_click}

Whether a tap on the touchpad clicks: one finger for left, two for right, three for middle.

- Default: libinput's default for the device, usually off.
- nil for devices that can't tap, and for every device when Hazel runs nested in a window, where it doesn't read devices through libinput.

### `device.natural_scroll: boolean?` {#natural_scroll}

Whether scrolling is turned around, so the content follows your fingers.

- Default: libinput's default for the device, usually off.
- nil for devices without the setting, and for every device when Hazel runs nested in a window.

### `device.output: Output?` {#output}

The monitor a touchscreen belongs to, where its touches land.

- Default: nil, which leaves the choice to Hazel: the monitor the system names for the device, otherwise a built-in panel, otherwise the first monitor.
- The monitor is remembered by its connector name, so it is used again after a replug. While it is unplugged or [ignored](./Output#ignored), this reads nil and touches land as if nothing was set.
- nil for a device that isn't a touchscreen.

**Errors** when set on a device that isn't a touchscreen, and for an output that was removed.

[`wm.outputs:name()`](./OutputList#name) is nil for a monitor that isn't there yet, and a touchscreen can show up before its monitor does. Set it from both sides:

```lua
local function use_touch_monitor()
	local screen = wm.outputs:name("DP-1")
	if not screen then return end
	for _, device in ipairs(wm.input.devices) do
		if device.capabilities:has("touch") then device.output = screen end
	end
end

wm.input:on("new_device", use_touch_monitor)
wm.outputs:on("added", use_touch_monitor)
```

### `device.seat: Seat?` <Badge type="info" text="read only" /> {#seat}

The seat the device is on.

- Inside `new_device`, after [`set_seat`](#set_seat), the seat the device is going to. nil if that seat doesn't exist yet: Hazel makes it once the handlers have run.

## Methods

### `device:set_seat(name: string) -> nil` {#set_seat}

Moves the device to the seat called `name`, making the seat if there is none.

- A seat exists while a device is on it. Moving the last device off a seat removes the seat.
- A seat gets a [Keyboard](./Keyboard) while a keyboard is on it and a [Pointer](./Pointer) while a pointer is on it.

**Errors** for an empty name.

```lua
wm.input:on("new_device", function(device)
	if device.name == "macro pad" then device:set_seat("macros") end
end)
```

### `device:on(event: "removed", fn: function) -> function` {#on}

Listens for this device's [event](#events), and returns a function that stops listening.

- Listeners are dropped after [`removed`](#removed).

**Errors** for any other event name, and once the device is unplugged.

## Events

### `"removed" (device: InputDevice)` {#removed}

The device was unplugged, or the program that made a virtual one destroyed it or disconnected. It is already gone from [`wm.input.devices`](./Input#devices).

- In the handler the device's properties and [`data`](./DataOwner#data) still read. Setting one is an error.
- A seat that only this device was on is already removed.
- Switching to another virtual terminal removes every hardware device. Coming back adds them again, with [`new_device`](./Input#new_device).

```lua
wm.input:on("new_device", function(device)
	device:on("removed", function(device)
		print(device.name, "unplugged")
	end)
end)
```
