# Class `PointerConstraint`

A client's request to lock the pointer in place or confine it to an area of one of its surfaces, as games and remote desktop viewers ask for. It arrives with the [`pointer_constraint`](./Input#pointer_constraint) request.

Hazel does nothing with a constraint on its own: it stays inactive until a handler calls [`activate`](#activate). An active constraint only acts while the pointer is over the surface that asked for it.

Granting constraints only to the window that has keyboard focus:

```lua
wm.input:on("pointer_constraint", function(constraint)
	local asking = constraint:window()
	if asking and #asking.focused_seats > 0 then constraint:activate() end
end)
```

## Methods

### `constraint:alive() -> boolean` {#alive}

False once the client has destroyed the constraint. After that `activate` and `deactivate` do nothing, `kind` gives nil and `is_active` false.

### `constraint:kind() -> "locked" | "confined" | nil` {#kind}

`"locked"` keeps the pointer where it is, `"confined"` keeps it inside an area. nil once the client has destroyed the constraint.

### `constraint:is_active() -> boolean` {#is_active}

Whether the constraint is in effect.

### `constraint:activate() -> nil` {#activate}

Puts the constraint in effect, and the client is told. While the pointer is over the surface:

- a lock stops the pointer moving. The client still gets the relative motion, which is what a game uses to turn the camera.
- a confinement keeps the pointer inside the area the client gave, or inside the whole surface when it gave none. An area made of several rectangles is treated as the smallest rectangle that holds them all.

Does nothing when the constraint is already active or has been destroyed.

### `constraint:deactivate() -> nil` {#deactivate}

Takes the constraint out of effect and tells the client, for example when its window loses focus. Does nothing when it is not active or has been destroyed.

```lua
wm.input:on("pointer_constraint", function(constraint)
	local asking = constraint:window()
	if not asking then return end
	constraint:activate()
	asking:on("focus", function(_, _, focused)
		if focused then constraint:activate() else constraint:deactivate() end
	end)
end)
```

### `constraint:pointer() -> Pointer` {#pointer}

The pointer the client wants to constrain.

### `constraint:window() -> Window?` {#window}

The window whose surface asked, including when the surface is one of the window's subsurfaces or popups. nil for a layer surface, or once the window has closed.
