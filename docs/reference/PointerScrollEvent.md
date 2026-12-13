# Class `PointerScrollEvent`

A scroll, from a device or from [`pointer:scroll`](./Pointer#scroll), passed to [`pointer_scroll`](./Input#pointer_scroll) handlers before the app under the pointer gets it. [Drawables](./Drawable#on) get it first, as `pointer_scroll`.

Super and the wheel changing a window's opacity, with the scroll kept from the app:

```lua
wm.input:on("pointer_scroll", function(event)
	if not event.modifiers.super then return end
	local target = event.pointer:window_under()
	if not target then return end
	event:prevent_default()
	local opacity = target.box.opacity() - event.delta.y / 150
	target.box.opacity = math.min(1, math.max(0.2, opacity))
end)
```

## Properties

### `event.pointer: Pointer` <Badge type="info" text="read only" /> {#pointer}

The pointer that scrolled.

### `event.delta: Point` <Badge type="info" text="read only" /> {#delta}

How far to scroll, in pixels. Positive `x` is right, positive `y` is down.

- A wheel notch is 15.
- A touchpad gives 0 on an axis when the fingers lift. Apps end kinetic scrolling on it.

### `event.source: "wheel" | "finger" | "continuous"` <Badge type="info" text="read only" /> {#source}

What did the scrolling: a mouse wheel, fingers on a touchpad, or a continuous source such as a trackball.

- A tilted wheel is `"wheel"`.
- For [`pointer:scroll`](./Pointer#scroll), the source it was given.

### `event.device: InputDevice?` <Badge type="info" text="read only" /> {#device}

The [device](./InputDevice) that scrolled.

- nil for events made from Lua with [`pointer:scroll`](./Pointer#scroll), and once the device is unplugged.

### `event.modifiers: Modifiers` <Badge type="info" text="read only" /> {#modifiers}

The modifiers on the keyboard of the pointer's seat.

- All false when the seat has no keyboard.

### `event.locks: LockKeys` <Badge type="info" text="read only" /> {#locks}

Whether Caps Lock and Num Lock are on. See [LockKeys](./LockKeys).

## Methods

### `event:prevent_default() -> nil` {#prevent_default}

Keeps the scroll from the app. Later `pointer_scroll` handlers still run.
