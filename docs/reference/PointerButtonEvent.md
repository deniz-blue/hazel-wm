# Class `PointerButtonEvent`

A button press or release, from a device or from [`pointer:press`](./Pointer#press). [`pointer_button`](./Input#pointer_button) handlers get it before the app under the pointer and can stop it. [Drawables](./Drawable#on) get it first, as `pointer_button`.

A right click on a window with Super held, kept from the app:

```lua
wm.input:on("pointer_button", function(event)
	if event.button ~= Button.Right or not event.modifiers.super then return end
	if not event.pointer:window_under() then return end
	event:prevent_default()
end)
```

## Properties

### `event.pointer: Pointer` <Badge type="info" text="read only" /> {#pointer}

The pointer whose button it is. [`event.pointer.position:now()`](./Pointer#position) is where the click happened.

### `event.button: MouseButton` <Badge type="info" text="read only" /> {#button}

Which button. Compare it with a `Button.*` value: `event.button == Button.Left`.

- Comparing with a string or number using `==` is always false. Use `tostring(event.button) == "Back"` to match by name.

### `event.pressed: boolean` <Badge type="info" text="read only" /> {#pressed}

true when the button went down, false when it came up.

### `event.device: InputDevice?` <Badge type="info" text="read only" /> {#device}

The [device](./InputDevice) the button is on.

- nil for events the config made itself, with [`pointer:press`](./Pointer#press) or [`pointer:click`](./Pointer#click), so `if not event.device` tells them apart.
- Also nil once the device is unplugged.

### `event.modifiers: Modifiers` <Badge type="info" text="read only" /> {#modifiers}

The modifiers on the keyboard of the pointer's seat.

- All false when the seat has no keyboard.

### `event.locks: LockKeys` <Badge type="info" text="read only" /> {#locks}

Whether Caps Lock and Num Lock are on. See [LockKeys](./LockKeys).

## Methods

### `event:prevent_default() -> nil` {#prevent_default}

Keeps the button from the app, and on a press keeps Hazel from focusing what was clicked. Later `pointer_button` handlers still run.

- [`pointer.buttons`](./Pointer#buttons) counts the button either way.
- Prevent the release as well as the press, or the app gets a release it never saw pressed.
