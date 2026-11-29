# Class `Seat`

A group of input devices with one keyboard focus and one pointer, from [`wm.input.seats`](./SeatList).

Hazel has one seat, `seat0`, and every device is on it. Two seat values compare equal with `==` when they are the same seat.

## Properties

### `seat.name: string` <Badge type="info" text="read only" /> {#name}

The seat's name, as clients see it in `wl_seat.name`.

### `seat.clipboard: SeatClipboard` <Badge type="info" text="read only" /> {#clipboard}

This seat's clipboard.

## Methods

### `seat:pointer() -> Pointer?` {#pointer}

The seat's pointer, or nil while no pointer device is on it.

### `seat:keyboard() -> Keyboard?` {#keyboard}

The seat's keyboard, or nil while no keyboard device is on it. When another keyboard device is added, the seat gets a new keyboard, so look it up again instead of keeping an old one around.

### `seat:focused() -> Window | Layer | nil` {#focused}

What this seat's keyboard is focused on. It is nil when nothing is focused, and also when the focus is on a lock surface or the seat has no keyboard. Check `kind` to tell a window from a layer.

`test/arrange.lua` finds the focused window this way:

```lua
local function focused_window()
	local target = seat:focused()
	if target and target.kind == "window" then return target end
end

local current = focused_window()
```

### `seat:focus(target: Window | Layer | nil) -> nil` {#focus}

Moves this seat's keyboard focus to `target`, or clears it with nil. Each seat has its own focus, so with several seats several windows can be focused at once.

It does nothing when the target is a hidden window, when the seat has no keyboard, or while the session is locked, where the lock screen keeps the focus. The window gets its [`focus`](./Window#focus) event once the move is done.

This is `arrange.focus` from `test/arrange.lua`, without the check for floating windows:

```lua
local function focus_and_raise(target)
	if not target then
		seat:focus(nil)
		return
	end
	seat:focus(target)
	target:raise()
end

focus_and_raise(window)
```
