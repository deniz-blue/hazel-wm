# Class `Keyboard`

A seat's keyboard, from [`seat:keyboard()`](./Seat#keyboard), [`event.keyboard`](./KeyEvent#keyboard) or the [`new_keyboard`](./Input#new_keyboard) event.

All keyboard devices on a seat share one keyboard. Plugging in another keyboard device gives the seat a new one with the default layout, so a config sets the layout in `new_keyboard`. That event fires for the keyboards found at startup but not again after a reload, so it also sets up the keyboards that are already there:

```lua
local function set_up_keyboard(new_keyboard)
	new_keyboard.layout = "us"
	new_keyboard.repeat_rate = 30
	new_keyboard.repeat_delay = 300
end

for _, each_seat in ipairs(wm.input.seats:all()) do
	local seat_keyboard = each_seat:keyboard()
	if seat_keyboard then set_up_keyboard(seat_keyboard) end
end
wm.input:on("new_keyboard", set_up_keyboard)
```

The layout and the repeat settings stay through a reload.

## Properties

### `keyboard.layout: string` {#layout}

Set it to an xkb layout name, such as `"us"` or `"de"`, the names `setxkbmap` takes. A comma list such as `"us,de"` loads several layouts.

It reads back as the display name of the active layout, such as `"English (US)"` or `"German"`, not the name it was set to.

A name xkb cannot load raises an error and leaves the layout as it was.

### `keyboard.repeat_rate: integer` {#repeat_rate}

How many times a second a held key repeats, 0 or more. The default is 25, and 0 turns repeating off.

Hazel keeps one repeat setting for every keyboard, so setting it on one keyboard sets it on all of them, and new keyboards get it too. Assigning it keeps the delay. A negative value raises an error.

### `keyboard.repeat_delay: integer` {#repeat_delay}

How many milliseconds a key is held before it starts repeating, 0 or more. The default is 200.

Like the rate, it is one setting for every keyboard. Assigning it keeps the rate, and a negative value raises an error.

## Methods

### `keyboard:seat() -> Seat?` {#seat}

The seat this keyboard is on, or nil when the seat has had a new keyboard since and this one is not in use any more.

### `keyboard:key(evdev_code: integer, state: "pressed" | "released") -> nil` {#key}

Presses or releases a key as if it came from the device. `evdev_code` is the value from linux `input-event-codes.h`, so 30 is A, 42 is left shift and 125 is left super.

The [`key`](./Input#key) handlers run before it returns, and then the key goes to the focused client unless a handler called `prevent_default()`. The event's `time` is 0. Any other `state` raises an error.

Release every key you press, or the client keeps it held.

```lua
local KEY_LEFTCTRL, KEY_C = 29, 46
keyboard:key(KEY_LEFTCTRL, "pressed")
keyboard:key(KEY_C, "pressed")
keyboard:key(KEY_C, "released")
keyboard:key(KEY_LEFTCTRL, "released")
```
