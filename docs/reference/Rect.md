# Class `Rect` <Badge type="tip" text="storable in data" />

A rectangle in logical pixels. Methods and operators return a new rect. Setting [`position`](#position) or [`size`](#size) changes the rect itself.

- Coordinates and sizes can have fractions.
- Where a Rect is expected, a table with `x`, `y`, `width` and `height`, or four numbers, works too.

One window on the left and two stacked on the right:

```lua
local gap = 8
local area = output:usable_area():inset(gap)
local main, stack = area:split("horizontal", 0.55, gap)
local upper, lower = stack:split("vertical", 0.5, gap)
for _, tile in ipairs({ main, upper, lower }) do
	print(tile)
end
```

## Constructors

### `Rect(x: number, y: number, width: number, height: number) -> Rect` {#numbers}

### `Rect(position: Point, size: Size) -> Rect` {#position-size}

## Properties

### `rect.x: number` <Badge type="info" text="read only" /> {#x}

The left edge.

### `rect.y: number` <Badge type="info" text="read only" /> {#y}

The top edge.

### `rect.width: number` <Badge type="info" text="read only" /> {#width}

Never negative. The right edge is `x + width`.

### `rect.height: number` <Badge type="info" text="read only" /> {#height}

Never negative. The bottom edge is `y + height`.

### `rect.position: Point` {#position}

The top-left corner, `x` and `y` as a [Point](./Point).

- Setting it moves this rect. Every variable holding this rect sees the change.
- Rects read from properties, such as `output.area.target`, are new on every read. Changing one changes nothing else.

### `rect.size: Size` {#size}

`width` and `height` as a [Size](./Size).

- Setting it resizes this rect and keeps the top-left corner where it is. The same sharing rules as `position` apply.

**Errors** for a negative width or height.

```lua
local tile = output:usable_area()
tile.size = tile.size / 2
tile.position = tile.position + Point(tile.width, 0)
```

## Methods

### `rect:contains(point: Point) -> boolean` {#contains}

Whether the point is inside the rect.

- The left and top edges are inside, the right and bottom edges are not. Two rects that touch never both contain a point.

```lua
local function output_under(point)
	for _, candidate in ipairs(wm.outputs:to_list()) do
		if candidate.area.target:contains(point) then return candidate end
	end
end
```

### `rect:intersects(other: Rect) -> boolean` {#intersects}

Whether the two rects overlap. Rects that only touch along an edge don't.

### `rect:intersection(other: Rect) -> Rect?` {#intersection}

The area both rects cover.

- nil when they don't overlap, including when they only touch.

### `rect:merge(other: Rect) -> Rect` {#merge}

The smallest rect that contains both, with any gap between them.

```lua
local bounds
for _, each in ipairs(wm.outputs:to_list()) do
	bounds = bounds and bounds:merge(each.area.target) or each.area.target
end
```

### `rect:inset(insets: Insets) -> Rect` {#inset}

Moves each side inwards by the [Insets](./Insets) side of the same name.

- A negative amount moves a side outwards.
- The size stops at 0.

```lua
local content = Rect(100, 100, 800, 600)
local frame = content:inset(Insets{ top = -28, right = -2, bottom = -2, left = -2 })
```

### `rect:inset(...: number) -> Rect` {#inset-numbers}

The numbers an [`Insets(...)`](./Insets#constructors) takes: one for every side, two for vertical and horizontal, or four in CSS order. `rect:inset(-3)` grows a small target by 3 pixels all round.

**Errors** for three amounts.

### `rect:center() -> Point` {#center}

The middle of the rect.

### `rect:constrain(point: Point) -> Point` {#constrain-point}

The nearest point inside the rect.

- A point already inside comes back unchanged.
- A point past the right or bottom edge lands 1 pixel inside it, so `rect:contains` is true for the result.
- With no width or height, that coordinate is pinned to `x` or `y`.

### `rect:constrain(other: Rect) -> Rect` {#constrain-rect}

`other`, moved the shortest distance that puts it inside. On an axis where it is bigger than this rect, it is shrunk to fit first.

```lua
local wanted = Rect(1700, 900, 640, 480)
local placed = output:usable_area():constrain(wanted)
```

### `rect:split(axis: "horizontal" | "vertical", ratio: number, gap: number?) -> Rect, Rect` {#split}

Two parts with `gap` between them: `"horizontal"` side by side, `"vertical"` one above the other.

- The first part gets `ratio` of the room left after the gap. The second gets the rest.
- `gap` defaults to 0. A gap wider than the rect leaves both parts empty, the second at the far edge.

**Errors** for a ratio outside 0 to 1, a negative gap, or another axis name.

```lua
local left, right = Rect(0, 0, 1000, 600):split("horizontal", 0.3, 10)
```

## Operators

### `rect + point -> Rect` {#add}

The rect moved by the point. `point + rect` works too.

```lua
local shifted = Rect(0, 0, 200, 100) + Point(15.5, -4)
```

### `rect * number -> Rect` {#multiply}

Position and size scaled by the number. `number * rect` works too.

- A negative number mirrors the rect through 0,0.

**Errors** when the other side isn't a number.

### `rect == other -> boolean` {#equals}

True only for the same rect object. Two rects made separately with the same edges are not equal, so compare the fields.

### `rect .. value -> string` {#concat}

The rect as text joined with `value` turned into text, on either side: `"in " .. Rect(0, 0, 10, 20)` is `"in Rect { x: 0, y: 0, width: 10, height: 20 }"`.
