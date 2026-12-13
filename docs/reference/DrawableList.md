# Class `DrawableList`

The drawables drawn against one window, output, cursor, the desktop or [container](./DrawableContainer). A list holds any kind of [Drawable](./Drawable).

Implements: <ReferenceIcon page="ReadonlyList" /> [`ReadonlyList<Drawable>`](./ReadonlyList)

What each list's drawables are placed against:

- [`window.drawables`](./Window#drawables): the window's box as drawn, animations included.
- [`output.drawables`](./Output#drawables): the whole output. Each drawable's [`layer`](./Drawable#layer) places it among windows and layer surfaces.
- `wm.drawables`: a box of size 0 at 0,0 in global coordinates, the ones windows have. Drawn on every output they overlap.
- [`cursor.drawables`](./Cursor#drawables): a box of size 0 at the pointer's hotspot. Drawn on every output they reach, in front of everything including the cursor image.

- [`container.drawables`](./DrawableContainer#drawables): the container's box, with its [`flow`](./DrawableContainer#flow) laying out the children that set no anchor.

In the two boxes of size 0, `right` and `bottom` measure from the point, so `right = 0, width = 40` ends at the point.

- A container is in one list at a time. Its children are in its own list, and can be in others too.
- Removing from a list while looping over it with `ipairs` skips items. Loop over [`drawables:to_list()`](./ReadonlyList#to_list) for that.
- A window's list goes when the window does, after its close animation. An output's list goes with the output.
- A reload empties every list for the new config to fill, except for [drawables kept in data](./Drawable#reloading), which stay where they were. If the new config fails to load, the old lists come back.

## Properties

### `window.drawables = drawables: Drawable[] | DrawableList | nil` {#assign}

Replaces the list's contents with `drawables`, in that order. Works the same on an output's, a cursor's and `wm.drawables`.

- nil empties the list.

**Errors** for a drawable listed twice, an item that isn't a Drawable, a drawable using `right` or `bottom` in `wm.drawables` or a cursor's list, and an output that is gone. Nothing changes.

```lua
local shadow = DrawableRect({ left = -8, right = -8, top = -8, bottom = -8, z = -2, radius = 14, color = "#00000040" })
local outline = DrawableRect({ left = -1, right = -1, top = -1, bottom = -1, z = -1, radius = 8, border_width = 1, border_color = "#ffffff30" })
local before = window.drawables:to_list()
window.drawables = { shadow, outline }
window.drawables = before
```

## Methods

### `drawables:add(drawable: Drawable) -> nil` {#add}

Adds `drawable` at the end of the list, in front of the others with the same [`z`](./Drawable#z). It can be in other lists at the same time.

**Errors** when it is already in this list, when the list's output is gone, and for a drawable using `right` or `bottom` added to `wm.drawables` or a cursor's list.

```lua
local snap_preview = DrawableRect({
	left = 0, top = 0, width = 0, height = 0, z = 50, visible = false,
	color = "#88c0d040", border_width = 2, border_color = "#88c0d0", radius = 8,
})
wm.drawables:add(snap_preview)
```

### `drawables:remove(drawable: Drawable) -> boolean` {#remove}

Takes `drawable` out of this list.

- false when it wasn't in the list.

### `drawables:clear() -> nil` {#clear}

Empties the list. The drawables themselves don't change and can be added again.
