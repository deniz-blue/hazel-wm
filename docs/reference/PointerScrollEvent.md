# Class `PointerScrollEvent`

What a [`pointer_scroll`](./Input#pointer_scroll) handler gets when a pointer scrolls, from a device or from [`pointer:scroll`](./Pointer#scroll). Handlers run before the client under the pointer gets the scroll.

Super and the wheel changing a window's opacity, with the scroll kept from the app:

```lua
wm.input:on("pointer_scroll", function(event)
	if not event.modifiers.super then return end
	local target = event.pointer:window_under()
	if not target then return end
	event:prevent_default()
	local opacity = target.box.opacity:target() - event.delta.y / 150
	target.box.opacity = math.min(1, math.max(0.2, opacity))
end)
```

## Properties

### `event.pointer: Pointer` <Badge type="info" text="read only" /> {#pointer}

The pointer that scrolled.

### `event.delta: Point` <Badge type="info" text="read only" /> {#delta}

How far to scroll, in the pixels the client gets: `x` across, positive to the right, and `y` down, positive downwards. A wheel notch is 15. A touchpad gives a 0 on an axis when the fingers lift, which ends kinetic scrolling in the client.

### `event.source: "wheel" | "finger" | "continuous"` <Badge type="info" text="read only" /> {#source}

What did the scrolling: a mouse wheel, fingers on a touchpad, or a continuous source such as a trackball. A tilted wheel is `"wheel"`. For [`pointer:scroll`](./Pointer#scroll) it is the source it was given.

### `event.modifiers: Modifiers` <Badge type="info" text="read only" /> {#modifiers}

The modifier keys held on the keyboard of the pointer's seat. All false when the seat has no keyboard.

## Methods

### `event:prevent_default() -> nil` {#prevent_default}

Keeps the scroll from the client. The other `pointer_scroll` handlers still run.
