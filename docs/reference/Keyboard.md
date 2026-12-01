# Class `Keyboard`

A seat's keyboard, from [`seat:keyboard()`](./Seat#keyboard) or [`event.keyboard`](./KeyEvent#keyboard).

All keyboard devices on a seat share one keyboard. It exists while a keyboard device is on the seat.

Layout and key repeat belong to each device: see [`device.keyboard_layout`](./InputDevice#keyboard_layout).

## Methods

### `keyboard:seat() -> Seat?` {#seat}

The seat this keyboard is on.

- nil once the seat has no keyboard.

### `keyboard:key(evdev_code: integer, state: "pressed" | "released") -> nil` {#key}

Presses or releases a key as if it came from a device on the seat. `evdev_code` is the value from Linux `input-event-codes.h`: 30 is A, 42 is left Shift, 125 is left Super.

- The [`key`](./Input#key) handlers run before it returns. The focused app then gets the key unless a handler prevented it.
- `state` may also be `"Pressed"` or `"Released"`.
- The event's `time` is 0 and its [`device`](./KeyEvent#device) is nil.
- The key is read with the layout of the keyboard device used last on the seat.
- Release every key you press, or the app thinks it is still held.

**Errors** for any other `state`.

```lua
local KEY_LEFTCTRL, KEY_C = 29, 46
keyboard:key(KEY_LEFTCTRL, "pressed")
keyboard:key(KEY_C, "pressed")
keyboard:key(KEY_C, "released")
keyboard:key(KEY_LEFTCTRL, "released")
```
