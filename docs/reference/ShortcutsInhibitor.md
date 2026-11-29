# Class `ShortcutsInhibitor`

A client's ask to get the keys that would otherwise be the compositor's shortcuts, from the [`shortcuts_inhibit_request`](./Input#shortcuts_inhibit_request) request.

Remote desktop viewers and virtual machines ask for this so that super and the other combinations reach the system inside them. Nothing is granted until a handler calls [`activate`](#activate).

Hazel does not tie an active inhibitor to focus. While any inhibitor on a seat is active, every key event from that seat has [`shortcuts_inhibited`](./KeyEvent#shortcuts_inhibited) set to true, whichever window is focused. To grant it only while its window has focus, follow the window's [`focus`](./Window#focus) event:

```lua
wm.input:on("shortcuts_inhibit_request", function(inhibitor)
	local requesting_window = inhibitor:window()
	if not requesting_window then return end
	requesting_window:on("focus", function(_, _, focused)
		if focused then inhibitor:activate() else inhibitor:deactivate() end
	end)
	if #requesting_window.focused_seats > 0 then inhibitor:activate() end
end)
```

Key handlers still run for every key. They check `event.shortcuts_inhibited` and leave the key alone, as `test/keys.lua` does.

## Methods

### `inhibitor:activate() -> nil` {#activate}

Grants it: tells the client it is active, and key events start reporting `shortcuts_inhibited`.

### `inhibitor:deactivate() -> nil` {#deactivate}

Takes it back: tells the client it is inactive, and the compositor's shortcuts work again. The client keeps the inhibitor and it can be activated again later.

### `inhibitor:is_active() -> boolean` {#is_active}

Whether it is granted right now.

### `inhibitor:window() -> Window?` {#window}

The window that asked, or nil when the surface is not a window's, for example a layer surface.
