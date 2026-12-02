# Class `Seat`

A group of input devices with one keyboard focus and one pointer, from [`wm.input.seats`](./SeatList).

Devices start on `seat0`. [`device:set_seat`](./InputDevice#set_seat) moves one to another seat, which is made for it. A seat exists while a device is on it.

## Properties

### `seat.data: table` <Badge type="info" text="read only" /> {#data}

A table that belongs to this seat. It [survives reloads](./Wm#data).

- It goes when the seat does, which is when its last device leaves it. After that it reads nil.

### `seat.name: string` <Badge type="info" text="read only" /> {#name}

The seat's name, such as `"seat0"`.

### `seat.clipboard: SeatClipboard` <Badge type="info" text="read only" /> {#clipboard}

This seat's [clipboard](./SeatClipboard).

### `seat.pointer: Pointer?` <Badge type="info" text="read only" /> {#pointer}

The seat's pointer.

- nil while no pointer device is on the seat.

### `seat.keyboard: Keyboard?` <Badge type="info" text="read only" /> {#keyboard}

The seat's keyboard.

- nil while no keyboard device is on the seat.

## Methods

### `seat:focused(kind: "window" | "layer" | nil) -> Window | Layer | nil` {#focused}

What this seat's keyboard is focused on. Check `kind` to tell a window from a layer.

- With `kind`, only a target of that kind: `seat:focused("window")` is nil while a layer has focus.
- nil when nothing is focused, when the lock screen has focus, and when the seat has no keyboard.

**Errors** for any other `kind`.

```lua
local window = seat:focused("window")
if window then window.states:set("fullscreen", true) end
```

### `seat:focus(target: Window | Layer | nil) -> nil` {#focus}

Moves this seat's keyboard focus to `target`. nil clears it.

- Does nothing for a hidden window, when the seat has no keyboard, and while the session is locked.
- The window's [`focus`](./Window#focus) event fires after this returns.

```lua
local function focus_and_raise(target)
	seat:focus(target)
	if target and target.kind == "window" then target.box:raise() end
end

focus_and_raise(window)
```

## Operators

### `seat == other -> boolean` {#equals}

True when both are the same seat.
