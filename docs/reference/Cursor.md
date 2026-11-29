# Class `Cursor`

What a pointer shows on screen, from [`pointer.cursor`](./Pointer#cursor). Each pointer has its own.

By default the cursor is whatever the app under the pointer asked for. Setting [`shape`](#shape) overrides that until it is set back to nil. A reload sets every field back to its default and empties [`drawables`](#drawables), so the new config sets them again; if the new config fails to load, the old settings come back.

A larger cursor with a ring around the hotspot, set up on every pointer:

```lua
local function style_cursor(cursor)
	cursor.size = 32
	cursor.drawables = {
		Drawable.rect({ left = -14, top = -14, width = 28, height = 28, radius = 14, border_width = 2, border_color = "#ffffff99" }),
	}
end

for _, seat in ipairs(wm.input.seats:all()) do
	local seat_pointer = seat:pointer()
	if seat_pointer then style_cursor(seat_pointer.cursor) end
end
wm.input:on("new_pointer", function(new_pointer) style_cursor(new_pointer.cursor) end)
```

## Properties

### `cursor.shape: CursorShapeName?` {#shape}

The shape Hazel shows instead of the app's. nil, the default, shows what the app under the pointer asked for. A shape set here replaces the app's choice even when the app draws its own cursor image.

The names are the cursor-shape-v1 ones, which are the CSS cursor names: `"default"`, `"context-menu"`, `"help"`, `"pointer"`, `"progress"`, `"wait"`, `"cell"`, `"crosshair"`, `"text"`, `"vertical-text"`, `"alias"`, `"copy"`, `"move"`, `"no-drop"`, `"not-allowed"`, `"grab"`, `"grabbing"`, `"e-resize"`, `"n-resize"`, `"ne-resize"`, `"nw-resize"`, `"s-resize"`, `"se-resize"`, `"sw-resize"`, `"w-resize"`, `"ew-resize"`, `"ns-resize"`, `"nesw-resize"`, `"nwse-resize"`, `"col-resize"`, `"row-resize"`, `"all-scroll"`, `"zoom-in"`, `"zoom-out"`, `"dnd-ask"` and `"all-resize"`. `"none"` hides the cursor. Any other name is an error.

`test/windower.lua` picks a resize shape from the edge under the pointer, and clears it over a window's content so the app's own cursor shows:

```lua
local EDGE_CURSORS = {
	top = "n-resize", bottom = "s-resize", left = "w-resize", right = "e-resize",
	top_left = "nw-resize", top_right = "ne-resize", bottom_left = "sw-resize", bottom_right = "se-resize",
}

local function show_edge(edge_name)
	pointer.cursor.shape = EDGE_CURSORS[edge_name]
end

show_edge("top_left")
show_edge(nil)
```

### `cursor.app_shape: string` <Badge type="info" text="read only" /> {#app_shape}

What the app under the pointer last asked for, whether or not [`shape`](#shape) overrides it: a shape name, `"surface"` when the app draws its own cursor image, or `"none"` when it hid the cursor.

### `cursor.size: number | Animated | nil` {#size}

The cursor's size in logical pixels. It is drawn at each output's scale, using the image in the theme whose size is closest to the physical pixels needed. It takes an [animated value](./Animated) and reads back as an Animated, or nil when unset.

nil uses `XCURSOR_SIZE` from Hazel's environment, or 24 when that is unset or not a positive number. A size that is not more than 0 is an error.

```lua
pointer.cursor.size = Anim.spring(48)
pointer.cursor.size = nil
```

### `cursor.theme: string?` {#theme}

The XCursor theme to load shapes from. nil uses `XCURSOR_THEME`, or `"default"` when that is unset. An empty or blank name is an error.

A shape the theme lacks is looked up under its older X cursor names, then falls back to the theme's `"default"` image, then to a small built-in arrow. Each shape is read from the theme's files the first time it is shown, and animated XCursor images play.

### `cursor.drawables: DrawableList` {#drawables}

Drawables drawn with the cursor, in front of everything including the cursor image. They are placed against the hotspot, a box of size 0, so `left` and `top` are offsets from the tip of the pointer. They are drawn on every output they reach.

Assigning a table replaces the list. `shape = "none"` with drawables gives a cursor made only of drawables:

```lua
pointer.cursor.shape = "none"
pointer.cursor.drawables = { Drawable.rect({ left = -4, top = -4, width = 8, height = 8, radius = 4, fill = "#ff8800" }) }
pointer.cursor.drawables = {}
pointer.cursor.shape = nil
```

## Events

Listen with `cursor:on(name, fn)`, which returns a function that stops listening. An unknown event name is an error.

### `"app_shape_changed" (cursor: Cursor)` {#app_shape_changed}

The app under the pointer asked for a different cursor, so [`app_shape`](#app_shape) changed. It fires when the pointer moves onto an app that wants another shape and also when the app changes its cursor while the pointer stands still. A request for the shape it already has does not fire it.

```lua
local stop = pointer.cursor:on("app_shape_changed", function(changed)
	print("app wants " .. changed.app_shape)
end)
stop()
```
