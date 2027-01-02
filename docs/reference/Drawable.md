# Class `Drawable` <Badge type="tip" text="storable in data" />

Something Hazel draws for the config: a rectangle, text, a PNG or SVG image, a live picture of a window, or a container of other drawables.

Subclasses: [`DrawableRect`](./DrawableRect), [`DrawableText`](./DrawableText), [`DrawableImage`](./DrawableImage), [`DrawableWindow`](./DrawableWindow), [`DrawableContainer`](./DrawableContainer)

Making a drawable draws nothing. It is drawn in every [DrawableList](./DrawableList) it is in, placed against that list's window, output, cursor or the desktop. One drawable can be in several lists. A change to it shows in all of them.

A frame and a title bar that follow a window as it moves and resizes:

```lua
local frame = DrawableRect{
	inset = Insets{ top = -28, right = -2, bottom = -2, left = -2 },
	z = -1, radius = 8, color = "#2e3440",
}
local title = DrawableText{
	left = 10, right = 10, top = -22,
	text = window.title or "", font = { size = 13, weight = 600 }, color = "#eceff4",
}
window.drawables = { frame, title }
window:on("title_changed", function(changed) title.text = changed.title or "" end)
window:on("focus", function(_, focused)
	frame.color = Animated.tween(focused and "#5e81ac" or "#2e3440", 150)
end)
```

## Reloading

A drawable kept in [`wm.data`](./DataOwner#data), or in the `data` of an object that is still there, survives a reload. The new config gets the same drawable, still in its lists. Every other drawable goes.

- It stays as the old config left it, so set again whatever you changed in the code.
- Adding it to a list it is already in is an error. Make and add it together, only when `data` doesn't have it yet.
- A list still goes with its window or output. A drawable kept in `wm.data` outlives it, in no list.
- An [ignored](./Output#ignored) output drops its list but keeps its `data`, so add a drawable kept there again in [`added`](./OutputList#added).

```lua
local function name_tag(window)
	local tag = DrawableText({ left = 8, top = -20, text = window.title or "", color = "#eceff4" })
	window.drawables:add(tag)
	return tag
end

wm.windows:on("new_window", function(window)
	window.data.tag = window.data.tag or name_tag(window)
	window:on("title_changed", function(changed) changed.data.tag.text = changed.title or "" end)
end)
```

## Constructors

Each kind is a class, and calling it makes one. The spec table sets fields by name, as if assigned one by one after making the drawable: the kind's own fields and the shared [properties](#properties). With a table and no other argument, `DrawableRect{ ... }` works without the parentheses.

**Errors** for a field the kind doesn't have, and for `kind`.

### `DrawableRect(spec: table?) -> DrawableRect` {#rect}

A rectangle with a colour, rounded corners and a border. See [`DrawableRect`](./DrawableRect).

### `DrawableText(spec: table?) -> DrawableText` {#text}

Text on one line, or several with `wrap`. See [`DrawableText`](./DrawableText).

### `DrawableImage(spec: table) -> DrawableImage` {#image}

A PNG or SVG file. See [`DrawableImage`](./DrawableImage).

**Errors** without `spec.path`, and when the file is missing or isn't a readable PNG or SVG.

### `DrawableWindow(spec: table) -> DrawableWindow` {#window}

A live picture of a window. See [`DrawableWindow`](./DrawableWindow).

**Errors** without `spec.window`.

### `DrawableContainer(spec: table?) -> DrawableContainer` {#container}

A box that holds other drawables and can lay them out in a row or column. See [`DrawableContainer`](./DrawableContainer).

### Shorthands {#shorthands}

A spec can also give its box in one go. These spread into the edge fields, and only work in a spec:

- `size = Size`: `width` and `height`.
- `position = Point`: `left` and `top`.
- `rect = Rect`: `left`, `top`, `width` and `height`.
- `inset = Insets`: `top`, `right`, `bottom` and `left`, each the [Insets](./Insets) side of the same name.

Each takes the value or a table of the same shape, not an [Animated](./Animated). Animate the fields one by one instead.

**Errors** when a shorthand and a field it sets are both given, when two shorthands set the same field, and when an axis ends up with all three of its fields.

```lua
local badge = DrawableRect{ size = Size(16, 16), right = 4, top = 4, radius = 8, color = "#bf616a" }
local shade = DrawableRect{ inset = Insets(0), color = Color(0, 0, 0, 0.4) }
```

## Anchoring

A drawable is placed inside its parent's box like CSS absolute positioning. Each axis takes any two of its three fields: `left`, `right` and `width` across, `top`, `bottom` and `height` down.

- `left` and `right`: stretched between the two edges.
- `left` and `width`, or `right` and `width`: that wide, pinned to that side.
- `width` alone: at the left edge.
- `left` or `right` alone, or neither: the drawable's own width. That is 0 for a rect, the image's width for an image, the window's width for a window picture and the text's width for text.

`top`, `bottom` and `height` work the same way down. Every kind has all six.

**Errors** when a third field is set on an axis that has two (clear one with nil first).

The parent's box is:

- in [`window.drawables`](./Window#drawables), the window's box as drawn, animations included.
- in [`output.drawables`](./Output#drawables), the whole output.
- in `wm.drawables`, a box of size 0 at 0,0 in global coordinates. `right` and `bottom` measure from that point, so `right = 0` ends the drawable at x 0.
- in [`cursor.drawables`](./Cursor#drawables), a box of size 0 at the pointer's hotspot, measured the same way.
- in a [`DrawableContainer`](./DrawableContainer), the container's box. With a [`flow`](./DrawableContainer#flow), a child that sets nothing on an axis is laid out in the flow instead of anchored.

```lua
local underline = DrawableRect({ left = 0, right = 0, bottom = -3, height = 2, color = "#88c0d0" })
window.drawables:add(underline)
underline.right = nil
underline.width = Animated.spring(120)
```

## Properties

`left`, `right`, `top`, `bottom`, `width` and `height` read back as an [Animated](./Animated) or nil. nil or false clears one.

**Errors** for a value outside a field's limits, and for a field the drawable's kind doesn't have.

### `drawable.kind: "rect" | "text" | "image" | "window" | "container"` <Badge type="info" text="read only" /> {#kind}

Which class made it. To change kind, make a new drawable.

### `drawable.left: number | Animated | nil` {#left}

Distance in from the parent's left edge. Negative goes outside it.

- Default: nil.
- -16384 to 16384.

### `drawable.right: number | Animated | nil` {#right}

Distance in from the parent's right edge.

- Default: nil.
- -16384 to 16384.

### `drawable.width: number | Animated | nil` {#width}

The drawable's width.

- Default: nil, the drawable's own width.
- 0 to 16384.
- On text it is the box the text is aligned in, and the width longer text is cut or wrapped to. See [`DrawableText`](./DrawableText).

### `drawable.top: number | Animated | nil` {#top}

Distance in from the parent's top edge. Negative goes outside it.

- Default: nil.
- -16384 to 16384.

### `drawable.bottom: number | Animated | nil` {#bottom}

Distance in from the parent's bottom edge.

- Default: nil.
- -16384 to 16384.

### `drawable.height: number | Animated | nil` {#height}

The drawable's height. On text it is the box [`align`](./DrawableText#align) places the lines in.

- Default: nil, the drawable's own height.
- 0 to 16384.

### `drawable.z: integer` {#z}

Order within the list. A higher z is in front.

- Default: 0.
- Drawables with the same z keep their list order, later in front.
- In a window's list, below 0 is behind the window. 0 or more is in front of it and behind its popups.
- In `wm.drawables`, below 0 is behind every window and 0 or more is in front of every window. Fullscreen windows cover both.

### `drawable.layer: "background" | "bottom" | "top" | "overlay" | nil` {#layer}

Where the drawable sits among windows and [layer surfaces](./Layer). Only an output's list uses it.

- Default: nil, the same as `"top"`.
- Front to back: overlay, fullscreen windows, top, other windows, bottom, background.
- Within one layer, layer surfaces are in front of drawables.

Use `"overlay"` to cover fullscreen windows too, and `"background"` for a wallpaper.

### `drawable.visible: boolean` {#visible}

Whether the drawable is drawn.

- Default: true.
- A hidden drawable stays in its lists. It gets no pointer events.
- In a flowing [container](./DrawableContainer) it takes no room, and with a [`child_spring`](./DrawableContainer#child_spring) it shrinks out or grows back.

### `drawable.drawn_rect: Rect?` <Badge type="info" text="read only" /> {#drawn_rect}

Where the drawable was last drawn, in global coordinates.

- nil before its first draw.
- In several lists, the most recent copy.
- Where it is placed in layout, whatever a clip cuts off.

## Methods

### `drawable:contains(point: Point) -> boolean` {#contains}

Whether `point`, in global coordinates, is inside the drawable where it was last drawn. Use it to hit-test a drawable.

- In several lists, true if the point is inside any of its copies.
- false before it is first drawn, while [`visible`](#visible) is false, and once it is in no list.
- For text, the box is the one the text sits in.

```lua
local close_button = DrawableRect{ right = 8, top = -24, width = 16, height = 16, radius = 8, color = "#bf616a" }
window.drawables:add(close_button)

wm.input:on("pointer_button", function(event)
	if event.button ~= Button.Left or not event.pressed then return end
	if close_button:contains(event.pointer.position:now()) then
		event:prevent_default()
		window:close()
	end
end)
```

### `drawable:on(event: string, handler: function) -> nil` {#on}

Calls `handler(event, drawable)` for pointer and touch events on this drawable. The events are:

- `"pointer_enter"` and `"pointer_leave"`, as a [PointerMoveEvent](./PointerMoveEvent), when the pointer comes into or leaves the drawable's [`drawn_rect`](#drawn_rect). They also fire when the drawable moves, appears or goes under a pointer that is not moving.
- `"pointer_move"`, as a PointerMoveEvent, for each move while the pointer is inside.
- `"pointer_button"`, a [PointerButtonEvent](./PointerButtonEvent).
- `"pointer_scroll"`, a [PointerScrollEvent](./PointerScrollEvent).
- `"touch_down"`, `"touch_move"`, `"touch_up"` and `"touch_cancel"`, a [TouchEvent](./TouchEvent).

The events have the same fields as the ones [`wm.input`](./Input) gets. Drawable handlers run first, then the [`wm.input`](./Input) ones, which run whatever the drawables did.

- Drawables are tried front to back, in the order they are drawn. A drawable behind a window or layer surface under the pointer is not reached.
- [`event:prevent_default()`](./PointerButtonEvent#prevent_default) stops the event from reaching the drawables behind and the app under the pointer. On `pointer_move` it also keeps the pointer where it was, the same as in a global handler.
- A button press keeps `pointer_move` and the release coming to the drawable that got the press, wherever the pointer goes, until the release.
- A finger stays with the drawables it went down on: its `touch_move`, `touch_up` and `touch_cancel` go to them wherever it goes, and to no others.
- [`event:prevent_default()`](./TouchEvent#prevent_default) on `touch_down` keeps the whole finger from the drawables behind and the app. On `touch_up` and `touch_cancel` it does nothing, so no drawable is left with a finger that never lifts.
- A tap fires no `pointer_button`. Something that should work with a finger listens for `touch_down` too.
- A drawable in several lists gets each event once.
- A hidden drawable gets nothing. For text, the area is the box the text sits in.

**Errors** for an event name that isn't one of these.

```lua
local button = DrawableRect({ right = 16, bottom = 16, width = 120, height = 36, radius = 8, color = "#3b4252" })
output.drawables:add(button)
button:on("pointer_enter", function() button.color = Animated.tween("#4c566a", 120) end)
button:on("pointer_leave", function() button.color = Animated.tween("#3b4252", 120) end)
button:on("pointer_button", function(event)
	if event.pressed and event.button == Button.Left then
		event:prevent_default()
		print("clicked")
	end
end)
button:on("touch_down", function(event)
	event:prevent_default()
	print("tapped")
end)
```

## Operators

### `drawable == other -> boolean` {#equals}

True when both are the same drawable, including one read back from a list's [`to_list()`](./ReadonlyList#to_list).
