# Class `PointerButtonEvent`

What a [`pointer_button`](./Input#pointer_button) or [`pointer_button_forwarded`](./Input#pointer_button_forwarded) handler gets when a button is pressed or released, from a device or from [`pointer:button`](./Pointer#button).

`pointer_button` handlers run before the client under the pointer gets the button and can stop it. `pointer_button_forwarded` handlers get the same event after the client got it, and do not fire for a button that was stopped.

A right click on a window with Super held, kept from the app, as `test/windower.lua` does for its Super drags:

```lua
wm.input:on("pointer_button", function(event)
	if event.button ~= Button.Right or not event.modifiers.super then return end
	if not event.pointer:window_under() then return end
	event:prevent_default()
end)
```

## Properties

### `event.pointer: Pointer` <Badge type="info" text="read only" /> {#pointer}

The pointer whose button it is. Read [`event.pointer:position()`](./Pointer#position) for where the click happened.

### `event.button: MouseButton` <Badge type="info" text="read only" /> {#button}

Which button. Compare it with a `Button.*` value: `event.button == Button.Left`. Comparing it with a string or a number with `==` is always false, since Lua only uses a userdata's `==` against another userdata; use `tostring(event.button) == "Back"` to match by name.

### `event.state: "Pressed" | "Released"` <Badge type="info" text="read only" /> {#state}

Capitalised, unlike the `state` that [`pointer:button`](./Pointer#button) takes.

### `event.modifiers: Modifiers` <Badge type="info" text="read only" /> {#modifiers}

The modifier keys held on the keyboard of the pointer's seat. All false when the seat has no keyboard.

## Methods

### `event:prevent_default() -> nil` {#prevent_default}

Keeps the button from the client, and `pointer_button_forwarded` does not fire for it. The other `pointer_button` handlers still run. [`pointer:buttons()`](./Pointer#buttons) counts the button either way.

Stop the release as well as the press. A release that is let through reaches the client even though it never saw the press. In a `pointer_button_forwarded` handler it does nothing, since the client already has the button.
