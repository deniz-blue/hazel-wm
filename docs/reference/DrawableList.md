# Class `DrawableList`

The drawables drawn against one window, output, cursor or the desktop.

Implements: [`List<Drawable>`](./List)

There are four kinds of list, and they differ in what their drawables are placed against:

- [`window.drawables`](./Window#drawables): the box the window is drawn in this frame, so drawables follow animated moves and sizes. `z` below 0 is behind the window, 0 or more is in front of it and below its popups.
- [`output.drawables`](./Output#drawables): the output's whole area. Each drawable's [`layer`](./Drawable#layer) places it among the layer surfaces and windows.
- `wm.drawables`: the global layout, the coordinates windows have. Drawables are placed by `left`, `top`, `width` and `height` only, since the layout has no right or bottom edge, and drawn on every output they overlap. `z` of 0 or more is in front of every window, below 0 behind every window; both are between the `bottom` and `top` layers, and fullscreen windows cover them.
- [`cursor.drawables`](./Cursor): the pointer's hotspot, a box of size 0, so `left` and `top` are offsets from it. They are drawn on every output they reach, in front of everything including the cursor image.

A window's list goes when the window does, after its close animation, and an output's goes with the output. A reload empties every list so the new script can fill them again; if the new script fails to load, the old lists come back.

## Properties

### `window.drawables = { a, b }` {#assign}

Assigning a table of drawables, or another DrawableList, replaces the list's contents, in that order. Drawables that were already in the list keep the pixels already drawn for them, so assigning a reordered copy of the list redraws nothing. A drawable listed twice raises, and so does an item that is not a Drawable; either way nothing changes. Assigning nil empties the list.

```lua
local shadow = Drawable.rect({ left = -8, right = -8, top = -8, bottom = -8, z = -2, radius = 14, fill = "#00000040" })
local outline = Drawable.rect({ left = -1, right = -1, top = -1, bottom = -1, z = -1, radius = 8, border_width = 1, border_color = "#ffffff30" })
local before = window.drawables:all()
window.drawables = { shadow, outline }
window.drawables = before
```

## Methods

### `drawables:add(drawable: Drawable) -> nil` {#add}

Adds `drawable` at the end of the list, which puts it in front of the others with the same `z`. Adding one that is already in this list raises; it can be in other lists at the same time. Adding to the list of an output that is gone raises, and so does adding a drawable that uses `right` or `bottom` to `wm.drawables`.

```lua
local snap_preview = Drawable.rect({
	left = 0, top = 0, width = 0, height = 0, z = 50, visible = false,
	fill = "#88c0d040", border_width = 2, border_color = "#88c0d0", radius = 8,
})
wm.drawables:add(snap_preview)
wm.drawables:remove(snap_preview)
```

### `drawables:remove(drawable: Drawable) -> boolean` {#remove}

Takes `drawable` out of this list. Returns true when it was in the list and false when it was not, so removing twice is safe. A window picture that is in no list any more lets go of the last frame of a closed window.

### `drawables:clear() -> nil` {#clear}

Empties the list. The drawables themselves are not changed and can be added again.
