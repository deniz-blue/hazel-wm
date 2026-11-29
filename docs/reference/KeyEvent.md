# Class `KeyEvent`

One key press or release, passed to [`key`](./Input#key) handlers.

For bindings, compare [`raw_key`](#raw_key) and [`modifiers`](#modifiers), and call [`prevent_default`](#prevent_default) on both the press and the release, so the client sees neither. `test/keys.lua` matches its bindings like this:

```lua
local function matches(binding, event)
	if event.raw_key ~= binding.key then return false end
	for _, modifier in ipairs({ "super", "shift", "ctrl", "alt" }) do
		if (binding.modifiers[modifier] or false) ~= event.modifiers[modifier] then return false end
	end
	return true
end

local close_binding = { key = Key.q, modifiers = { super = true } }
wm.input:on("key", function(event)
	if wm.is_session_locked or event.shortcuts_inhibited then return end
	if matches(close_binding, event) then
		event:prevent_default()
		if event.state == "Pressed" then
			local focused = seat:focused()
			if focused and focused.kind == "window" then focused:close() end
		end
	end
end)
```

## Properties

### `event.keyboard: Keyboard` <Badge type="info" text="read only" /> {#keyboard}

The keyboard the key came from.

### `event.state: "Pressed" | "Released"` <Badge type="info" text="read only" /> {#state}

Capitalised, unlike the state [`keyboard:key`](./Keyboard#key) takes.

### `event.key: Keysym` <Badge type="info" text="read only" /> {#key}

The symbol the key produces with the current layout and modifiers, so shift and A gives `A`. It is `NoSymbol` when the key produces several symbols at once; [`keys`](#keys) has them all.

### `event.raw_key: Keysym` <Badge type="info" text="read only" /> {#raw_key}

The symbol without modifiers, so shift and A gives `a`. When the active layout has no Latin letters, it comes from the first layout that has them, so a binding on `Key.q` still works with a Russian layout active. Use it for bindings.

### `event.keys: Keysym[]` <Badge type="info" text="read only" /> {#keys}

Every symbol the key produces with the current layout and modifiers, in a new table. Usually one.

### `event.modifiers: Modifiers` <Badge type="info" text="read only" /> {#modifiers}

The modifiers after this key took effect: pressing shift gives `shift = true` on that same event, and releasing it gives false.

### `event.keycode: number` <Badge type="info" text="read only" /> {#keycode}

The xkb keycode, which is the evdev code plus 8, so A is 38. [`keyboard:key`](./Keyboard#key) takes the evdev code.

### `event.time: number` <Badge type="info" text="read only" /> {#time}

The device's timestamp in milliseconds. Keys sent with `keyboard:key` have 0.

### `event.serial: number` <Badge type="info" text="read only" /> {#serial}

The Wayland serial the event got.

### `event.shortcuts_inhibited: boolean` <Badge type="info" text="read only" /> {#shortcuts_inhibited}

True while a [ShortcutsInhibitor](./ShortcutsInhibitor) on this keyboard's seat is active. Hazel does not act on it; key handlers check it and leave the key to the client.

## Methods

### `event:prevent_default() -> nil` {#prevent_default}

Keeps the key from the focused client, or from the lock screen while the session is locked. Handlers that run after it still see the event.

Prevent the press and the release together. A client that got only one of them thinks the key is still held, or sees a release it never saw pressed.
