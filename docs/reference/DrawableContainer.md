# Class `DrawableContainer` <Badge type="tip" text="storable in data" />

A box that holds other drawables, made with [`DrawableContainer(spec)`](./Drawable#constructors). It draws nothing itself.

Extends: [`Drawable`](./Drawable)

`DrawableContainer(spec)` takes the same fields by name: the ones below and the [shared ones](./Drawable#properties).

- The children are a [DrawableList](./DrawableList) in [`drawables`](#drawables), placed against the container's box like a window's drawables are placed against the window.
- Without [`flow`](#flow), children are only anchored, the same as in any other list.
- With `flow`, a child that sets none of `left`, `right`, `top` or `bottom` on an axis is laid out in a row or column. One that sets any of them stays anchored and is left out of the flow.
- A background is a child like any other: `DrawableRect{ inset = Insets(0), z = -1 }`.

A menu with a background that grows as rows are added:

```lua
local background = DrawableRect({ inset = Insets(0), z = -1, radius = 8, color = "#2e3440" })
local menu = DrawableContainer({
	left = 20, top = 20, width = 180,
	flow = "column", gap = 2, padding = Insets(6),
	child_spring = { stiffness = 400, damping_ratio = 1 },
	drawables = { background },
})
output.drawables:add(menu)

local function add_row(label)
	local row = DrawableText({ text = label, height = 24, font = { size = 14 }, color = "#eceff4" })
	row:on("pointer_enter", function() row.color = Animated.tween("#88c0d0", 100) end)
	row:on("pointer_leave", function() row.color = Animated.tween("#eceff4", 100) end)
	menu.drawables:add(row)
	return row
end
add_row("one")
add_row("two")
```

## Layout

The box's size on an axis comes from above when `width` is set, or `left` and `right` together (`height`, or `top` and `bottom`, down). Otherwise it is as large as the children in the flow plus [`padding`](#padding). A container with no flow and no size is 0 on that axis.

In a flow:

- Children go one after the other along the flow axis, [`gap`](#gap) apart, inside the padding.
- Across the flow, a child with no size of its own stretches to fill the box. One with its own `width` or `height` keeps it, at the start edge.
- Text and window pictures without a size take their own size.
- A hidden child takes no room.
- Containers nest. An inner container with its own flow lays out its children the same way.

Layout runs again every frame while anything it reads is animating: a size, `gap`, `padding`, a child's size, or a child growing in or out.

## Adding and removing children

With [`child_spring`](#child_spring) set, a child added to a flowing container grows from 0 along the flow axis, and its box clips what it shows while it grows. A child that is removed, or hidden with `visible = false`, shrinks to 0 and then goes. It is still drawn while it shrinks.

- The cross axis animates only when the container wraps on it.
- Text changes snap. Nothing animates the text itself.
- Without `child_spring`, everything snaps.
- Children added before the container's first draw are there at once.

## Pointer events

A container takes the same [events](./Drawable#on) as any drawable. Its handlers run after its children's, while the pointer is inside the container's own box.

With [`clip`](#clip), a child is hit only where it shows inside the box.

## Properties

### `drawable.drawables: DrawableList` {#drawables}

The children. Assigning a table or list replaces them, the same as [`window.drawables = ...`](./DrawableList#assign).

- A child's `z` orders it among its siblings. The container's own `z` orders the whole group among its neighbours.
- A child's `layer` does nothing. Only an output's list uses it.
- A container can be in one list at a time. A drawable inside a container can be in other lists as well.

**Errors** when a container would end up inside itself, and when a container child is already in another list.

### `drawable.flow: "row" | "column" | nil` {#flow}

How children without an anchor on an axis are laid out.

- Default: nil, children are only anchored.
- `"row"`: left to right. `"column"`: top to bottom.

### `drawable.gap: number | Animated` {#gap}

Space between children in the flow.

- Default: 0.
- 0 to 16384.

### `drawable.padding: Insets | Animated` {#padding}

Space between the box's edges and the flowing children.

- Default: `Insets(0)`.
- Anchored children are placed against the box, not inside the padding.
- Reads back as an [Animated](./Animated) of [Insets](./Insets).

### `drawable.clip: boolean` {#clip}

Whether children are cut off at the container's box.

- Default: false.
- Popups shown by a [DrawableWindow](./DrawableWindow#popups) child are not cut.

### `drawable.child_spring: SpringOptions | nil` {#child_spring}

The spring children use to grow in and shrink out, with the options of [`Animated.spring`](./Animated#spring): `stiffness` and `damping_ratio`.

- Default: nil, children appear and go at once.
- Only used with a [`flow`](#flow).
