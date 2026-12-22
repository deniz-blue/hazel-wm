# Class `PointerConstraint`

An app's request to lock the pointer in place or keep it inside an area, as games and remote desktop viewers ask for. It arrives with the [`pointer_constraint`](./Input#pointer_constraint) request.

- Needs no handler. Hazel puts it in effect while the window has keyboard focus on the pointer's seat and the pointer is over the surface, inside the area the app gave.
- Hazel takes it out when the window loses focus. An app that asks while unfocused gets it once its window is focused.
- A layer that asks is treated the same way.
- After [`prevent_default`](#prevent_default) Hazel does neither, and only [`activate`](#activate) and [`deactivate`](#deactivate) switch it.
- An active constraint only acts while the pointer is over the surface that asked.

Refusing one app:

```lua
wm.input:on("pointer_constraint", function(constraint)
	local asking = constraint.window
	if asking and asking.app_id == "org.remmina.Remmina" then constraint:prevent_default() end
end)
```

## The cursor under a lock {#cursor}

An app that hides its cursor for a lock gets it kept hidden, also if it asks for one again right after, as some games do.

- Applies when the app hid its cursor before asking for the lock or at any time after, while the lock is in effect.
- Ends when the lock goes out of effect. The cursor the app asked for last is shown again.
- An app that locks without hiding its cursor keeps it on screen, as when dragging a slider.
- A cursor the app sets after the pointer has left and come back is shown, unless it hides it again.
- A confinement never hides the cursor.

## Properties

### `constraint.is_alive: boolean` <Badge type="info" text="read only" /> {#is_alive}

False once the app has destroyed the constraint.

### `constraint.kind: "locked" | "confined" | nil` <Badge type="info" text="read only" /> {#kind}

`"locked"` keeps the pointer where it is. `"confined"` keeps it inside an area.

- nil once the app has destroyed the constraint.

### `constraint.is_active: boolean` <Badge type="info" text="read only" /> {#is_active}

Whether the constraint is in effect.

- false once the app has destroyed the constraint.

### `constraint.pointer: Pointer` <Badge type="info" text="read only" /> {#pointer}

The pointer the app wants to constrain.

### `constraint.window: Window?` <Badge type="info" text="read only" /> {#window}

The window that asked, also when one of its popups asked.

- nil for a layer, and once the window has closed.

## Methods

### `constraint:prevent_default() -> nil` {#prevent_default}

Hazel no longer activates or deactivates this constraint itself. Call it in the [`pointer_constraint`](./Input#pointer_constraint) handler to refuse the request.

- A constraint that is already active stays active.
- Lasts as long as the constraint. A new request from the app starts over.

### `constraint:activate() -> nil` {#activate}

Puts the constraint in effect and tells the app. While the pointer is over the surface:

- A lock stops the pointer moving. The app still gets relative motion, which a game uses to turn the camera.
- A confinement keeps the pointer inside the area the app gave, or the whole surface when it gave none. An area of several rectangles counts as the smallest rectangle around them all.

Does nothing when already active or destroyed.

- Hazel still takes it out when the window isn't focused, unless [`prevent_default`](#prevent_default) was called.

### `constraint:deactivate() -> nil` {#deactivate}

Takes the constraint out of effect and tells the app. Hazel doesn't put it back, as after [`prevent_default`](#prevent_default).

- Nothing is sent to the app when the constraint isn't active.

Switching a lock with a key instead of by focus:

```lua
local asked

wm.input:on("pointer_constraint", function(constraint)
	constraint:prevent_default()
	asked = constraint
end)

wm.input:on("key", function(event)
	if not (asked and event.pressed and event.raw_key == Key.F12) then return end
	if asked.is_active then asked:deactivate() else asked:activate() end
end)
```
