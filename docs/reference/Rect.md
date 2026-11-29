# Class `Rect`

A rectangle of whole logical pixels, made with [`Rect(...)`](./globals#rect-numbers). Every method returns a new rect; a rect never changes after it is made.

Wherever a Rect is expected, a table with `x`, `y`, `width` and `height`, or four numbers in a row, works too.

A layout is mostly splitting and insetting rects. This is the master and stack layout from `test/layouts/master.lua`, cut down to one window on the left and two on the right:

```lua
local gap = 8
local area = output:usable_area():inset(gap)
local main, stack = area:split("horizontal", 0.55, gap)
local upper, lower = stack:split("vertical", 0.5, gap)
for _, tile in ipairs({ main, upper, lower }) do
	print(tile)
end
```

## Properties

### `rect.x: number` <Badge type="info" text="read only" /> {#x}

The left edge. Assigning to any field raises an error; make a new rect instead, for example with `rect + Point(dx, dy)` or `Rect(x, y, width, height)`.

### `rect.y: number` <Badge type="info" text="read only" /> {#y}

The top edge.

### `rect.width: number` <Badge type="info" text="read only" /> {#width}

Never negative: making a rect with a negative size raises an error. The right edge is `x + width`, and the column at `x + width` is outside the rect.

### `rect.height: number` <Badge type="info" text="read only" /> {#height}

Never negative. The bottom edge is `y + height`.

## Methods

### `rect:contains(point: Point) -> boolean` {#contains}

Whether the point is inside. The left and top edges are inside, the right and bottom ones are not, so two rects that touch never both contain the same point. The point can be fractional.

```lua
local function output_under(point)
	for _, candidate in ipairs(wm.outputs:all()) do
		if candidate:area():contains(point) then return candidate end
	end
end
```

### `rect:intersects(other: Rect) -> boolean` {#intersects}

Whether the two overlap. Rects that only touch along an edge do not.

### `rect:intersection(other: Rect) -> Rect?` {#intersection}

The part both cover, or nil when they don't overlap, including when they only touch.

### `rect:merge(other: Rect) -> Rect` {#merge}

The smallest rect that contains both, gaps between them included. Raises if the result is outside the 32-bit range.

```lua
local bounds
for _, each in ipairs(wm.outputs:all()) do
	bounds = bounds and bounds:merge(each:area()) or each:area()
end
```

### `rect:inset(top: number, right: number, bottom: number, left: number) -> Rect` {#inset}

Moves each side inwards by its amount, in the order CSS uses. A negative amount moves a side outwards, which turns a window's content box into its frame. The size never goes below 0x0. Amounts are whole pixels; fractions are dropped toward zero.

Two or three amounts raise an error.

```lua
local content = Rect(100, 100, 800, 600)
local titlebar = 28
local frame = content:inset(-titlebar, -2, -2, -2)
```

### `rect:inset(amount: number) -> Rect` {#inset-all}

The same amount on every side. `rect:inset(-3)` grows the rect by 3 pixels all round, which makes a small target easier to hit.

### `rect:center() -> Point` {#center}

The middle of the rect. It can be halfway between pixels, such as `x = 2.5` for a rect 5 wide at 0.

### `rect:constrain(point: Point) -> Point` {#constrain-point}

The nearest point inside. A point already inside comes back unchanged, and one past the right or bottom edge lands on the last pixel inside, so `rect:contains` is true for the result. A rect with no width or height pins that coordinate to its `x` or `y`.

### `rect:constrain(other: Rect) -> Rect` {#constrain-rect}

`other` moved the least distance that puts it inside. On any axis where it is bigger than this rect, it is first shrunk to fit. Use it to keep a floating window on its output:

```lua
local wanted = Rect(1700, 900, 640, 480)
local placed = output:usable_area():constrain(wanted)
```

### `rect:split(axis: "horizontal" | "vertical", ratio: number, gap: number?) -> Rect, Rect` {#split}

Two parts with `gap` (default 0) between them: `"horizontal"` side by side, `"vertical"` one above the other.

The first part gets `ratio` of the room left after the gap, rounded to a whole pixel, and the second gets the rest, so the two always add up. A gap wider than the rect leaves both parts 0 wide, the second at the far edge.

A ratio outside 0 to 1, a negative gap or another axis name raises an error.

```lua
local left, right = Rect(0, 0, 1000, 600):split("horizontal", 0.3, 10)
```

## Operators

### `rect + point -> Rect` {#add}

Also `point + rect`. The rect moved by the point. The new position rounds to whole pixels, and the size stays.

```lua
local shifted = Rect(0, 0, 200, 100) + Point(15.6, -4)
```

### `rect * number -> Rect` {#multiply}

Also `number * rect`. Position and size scaled. Each edge is scaled and rounded on its own, so rects that touched still touch. Multiplying a rect by anything but a number raises an error.

### `rect == other -> boolean` {#equals}

True only when both sides are the same rect. Two rects with the same edges made separately are not equal, so compare the fields.
