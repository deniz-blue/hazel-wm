# Class `KeyEvent`

One key press or release, passed to [`key`](./Input#key) handlers.

For bindings, compare [`raw_key`](#raw_key) and [`modifiers`](#modifiers), and prevent both the press and the release:

```lua
wm.input:on("key", function(event)
	if wm.is_session_locked or event.shortcuts_inhibited then return end
	if event.raw_key == Key.q and event.modifiers == Modifiers("super") then
		event:prevent_default()
		if event.pressed then
			local focused = seat:focused()
			if focused then focused:close() end
		end
	end
end)
```

## Properties

### `event.keyboard: Keyboard` <Badge type="info" text="read only" /> {#keyboard}

The keyboard the key came from.

### `event.pressed: boolean` <Badge type="info" text="read only" /> {#pressed}

true when the key went down, false when it came up.

### `event.key: Keysym` <Badge type="info" text="read only" /> {#key}

The symbol the key produces with the current layout and modifiers. Shift and A gives `A`.

- For a [virtual keyboard](./InputDevice#virtual-devices), the layout is the keymap its program sent.
- `NoSymbol` when the key produces several symbols at once. [`keys`](#keys) has them all.

### `event.raw_key: Keysym` <Badge type="info" text="read only" /> {#raw_key}

The symbol without modifiers. Shift and A gives `a`. Use it for bindings.

- When the active layout has no Latin letters, it comes from the first layout that has them, so a binding on `Key.q` still works with a Russian layout.

### `event.keys: Keysym[]` <Badge type="info" text="read only" /> {#keys}

Every symbol the key produces with the current layout and modifiers. Usually one.

### `event.device: InputDevice?` <Badge type="info" text="read only" /> {#device}

The [device](./InputDevice) the key came from.

- nil for events the config made itself, with [`keyboard:press`](./Keyboard#press) or [`keyboard:tap`](./Keyboard#tap), so `if not event.device` tells them apart.
- Also nil once the device is unplugged.

```lua
wm.input:on("key", function(event)
	if not (event.device and event.device.name == "macro pad") then return end
	event:prevent_default()
	if event.pressed and event.raw_key == Key.F13 then Process.spawn("foot") end
end)
```

### `event.modifiers: Modifiers` <Badge type="info" text="read only" /> {#modifiers}

The modifiers after this key took effect. Pressing Shift gives `shift = true` on that same event, releasing it gives false.

- `event.modifiers == Modifiers("super")` is true only while Super and nothing else is held. Caps Lock and Num Lock don't count, see [`locks`](#locks).

### `event.keycode: number` <Badge type="info" text="read only" /> {#keycode}

The xkb keycode, which is the evdev code plus 8. A is 38.

### `event.time: number` <Badge type="info" text="read only" /> {#time}

When the key went down or came up, in milliseconds on the system's monotonic clock.

### `event.serial: number` <Badge type="info" text="read only" /> {#serial}

A number that grows with each input event.

### `event.shortcuts_inhibited: boolean` <Badge type="info" text="read only" /> {#shortcuts_inhibited}

Whether a [ShortcutsInhibitor](./ShortcutsInhibitor) is active on this keyboard's seat. Hazel doesn't act on it. Key handlers check it and leave the key to the app.

### `event.locks: LockKeys` <Badge type="info" text="read only" /> {#locks}

Whether Caps Lock and Num Lock are on. See [LockKeys](./LockKeys).

## Methods

### `event:prevent_default() -> nil` {#prevent_default}

Keeps the key from the focused app, or from the lock screen while the session is locked. Later handlers still see the event.

- Prevent the press and the release together. An app that gets only one of them thinks the key is held, or sees a release it never saw pressed.
