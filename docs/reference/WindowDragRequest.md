# Class `WindowDragRequest`

What a [`move_request`](./Window#move_request) or [`resize_request`](./Window#resize_request) carries: the app asking to be dragged with the pointer or with a finger.

The app sends it when a button is pressed or a finger lands on its title bar or edge.

- Only comes through while that button is held or that finger is down.
- [`request.pointer`](#pointer) is nil when a finger started it. A handler that uses the pointer checks [`request.finger`](#finger) first.
- Unless a handler calls [`request:prevent_default()`](#prevent_default), Hazel then moves or resizes the window:
  - with the pointer, until every button is up. The pointer is [grabbed](./Pointer#grab) for that long, and `pointer_move` handlers still run before each step.
  - with the finger, until it lifts or is cancelled. The app is told that its touches are cancelled. [`touch_move`](./Input#touch_move) handlers still run before each step, and preventing one holds the window still.
- A resize sets [`box.size`](./WindowBox#size) back to nil, so the window is drawn at the size the app draws. A [`resized`](./Window#resized) handler may set it again.
- A resize sets the `resizing` [state](./WindowStates) until it ends.
- A resize keeps the opposite edge where it was and stays within the app's [`min_size`](./Window#min_size) and [`max_size`](./Window#max_size).
- Nothing happens for a maximized or fullscreen window, or for a resize whose `edges` is `"none"`.

```lua
local pinned = {}

window:on("move_request", function(request, window)
	if pinned[window.id] then request:prevent_default() end
end)
```

## Properties

### `request.window: Window` <Badge type="info" text="read only" /> {#window}

The window that asked. The same one the handler gets last.

### `request.seat: Seat` <Badge type="info" text="read only" /> {#seat}

The seat whose pointer or finger it is.

### `request.pointer: Pointer?` <Badge type="info" text="read only" /> {#pointer}

The pointer whose button is held, nil when a finger started it. Follow it with `pointer_move` events, or read `request.pointer.position:now()` for where the drag starts.

### `request.finger: integer?` <Badge type="info" text="read only" /> {#finger}

The finger that started it, the same number as [`event.finger`](./TouchEvent#finger) in touch events. nil when the pointer did.

```lua
window:on("move_request", function(request)
	if request.finger then return end
	request:prevent_default()
	request.pointer:grab()
end)
```

### `request.edges: string?` <Badge type="info" text="read only" /> {#edges}

Which edge or corner the app wants to drag: `"top"`, `"bottom"`, `"left"`, `"right"`, `"top_left"`, `"top_right"`, `"bottom_left"` or `"bottom_right"`.

- `"none"` when the app didn't say.
- nil for a move. A `resize_request` always has a value.

## Methods

### `request:prevent_default() -> nil` {#prevent_default}

Keeps Hazel from dragging the window. The handler can drag it some other way, or leave it where it is.
