# Class `Keyboard`

A seat's keyboard, from [`seat.keyboard`](./Seat#keyboard) or [`event.keyboard`](./KeyEvent#keyboard).

All keyboard devices on a seat share one keyboard. It exists while a keyboard device is on the seat.

Layout and key repeat belong to each device: see [`device.keyboard_layout`](./InputDevice#keyboard_layout).

## Properties

### `keyboard.seat: Seat?` <Badge type="info" text="read only" /> {#seat}

The seat this keyboard is on.

- nil once the seat has no keyboard.

### `keyboard.modifiers: Modifiers` <Badge type="info" text="read only" /> {#modifiers}

The modifiers held now, across every keyboard device on the seat.

```lua
if seat.keyboard.modifiers.shift then step = step * 10 end
```

### `keyboard.locks: LockKeys` <Badge type="info" text="read only" /> {#locks}

The lock keys that are on now.

### `keyboard.pressed: KeysymSet` <Badge type="info" text="read only" /> {#pressed}

The keys held now, as [`Keysym`](./Keysym)s read without modifiers: with Shift and W held it holds `w` and `Shift_L`, not `W`.

```lua
local keys = seat.keyboard.pressed
if keys:has(Key.space) or keys.Escape then return end
```

## Methods

### `keyboard:press(key: Keysym) -> nil` {#press}

Presses a key as if it came from a device on the seat, through the key that gives `key` without modifiers in the current layout (the layout of the device used last).

- The [`key`](./Input#key) handlers run before it returns. The focused app then gets the key unless a handler prevented it.
- No Shift is added: to type `W`, press `Shift_L`, tap `w`, release `Shift_L`.
- The event's [`device`](./KeyEvent#device) is nil.
- Release every key you press, or the app thinks it is still held. For a single stroke there is [`keyboard:tap`](#tap).

**Errors** when no key in the current layout gives `key` without modifiers.

```lua
keyboard:press(Key.Control_L)
keyboard:tap(Key.c)
keyboard:release(Key.Control_L)
```

### `keyboard:release(key: Keysym) -> nil` {#release}

Releases a key pressed with [`keyboard:press`](#press), found the same way.

### `keyboard:tap(key: Keysym) -> nil` {#tap}

[`keyboard:press`](#press) and then [`keyboard:release`](#release), on the same key.

**Errors** as [`keyboard:press`](#press) does.

```lua
keyboard:tap(Key.Return)
```
