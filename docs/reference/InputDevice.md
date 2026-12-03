# Class `InputDevice`

One keyboard, mouse, touchpad or other device. Get one from [`wm.input.devices`](./Input#devices), the [`new_device`](./Input#new_device) event, or `event.device` on key and pointer events.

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

Each time the config loads, every device starts from the defaults on `seat0` and `new_device` runs for it. Hazel then changes only what differs from how the device already is.

- Delete a line and save, and that setting goes back to its default.
- Saving without a change to the result touches nothing. No seat is remade and no window loses focus.
- A value set outside `new_device` applies at once and lasts until the next reload or until the device is plugged in again.

A setting the device doesn't have reads as nil.

**Errors** when setting one the device doesn't have, and when reading or setting anything but [`data`](#data) once the device is unplugged. [`removed`](#removed) handlers can still read it.

## Properties

### `device.data: table` <Badge type="info" text="read only" /> {#data}

A table that belongs to this device. It [survives reloads](./Wm#data).

- It goes when the device is unplugged, after the [`removed`](#removed) handlers have run. From then on it reads nil, without the error the other properties raise.

### `device.name: string` <Badge type="info" text="read only" /> {#name}

The name the device reports, such as `"Logitech G502 HERO"`. Two devices of the same model have the same name.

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

The device was unplugged. It is already gone from [`wm.input.devices`](./Input#devices).

- In the handler the device's properties and [`data`](#data) still read. Setting one is an error.
- A seat that only this device was on is already removed.
- Switching to another virtual terminal removes every device. Coming back adds them again, with [`new_device`](./Input#new_device).

```lua
wm.input:on("new_device", function(device)
	device:on("removed", function(device)
		print(device.name, "unplugged")
	end)
end)
```

## Operators

### `device == other -> boolean` {#equals}

True when both are the same device.
