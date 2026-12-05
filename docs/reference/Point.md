# Class `Point` <Badge type="tip" text="storable in data" />

A position or an offset in logical pixels.

- Where a Point is expected, a table with `x` and `y`, or two numbers in a row, works too.

```lua
local area = output:usable_area()
local top_left = area.position
local inset_corner = top_left + Point(16, 16)
local halfway = (top_left + area:center()) * 0.5
```

## Constructors

### `Point(x: number, y: number) -> Point` {#new}

## Properties

### `point.x: number` <Badge type="info" text="read only" /> {#x}

The horizontal position, growing to the right.

### `point.y: number` <Badge type="info" text="read only" /> {#y}

The vertical position, growing downwards.

## Methods

### `point:add(other: Point) -> nil` {#add}

Adds `other` to this point in place. Every variable holding this point sees the change.

- Points read from properties, such as `window.box.position:now()`, are new on every read. Changing one changes nothing else.

```lua
local cursor_target = Point(100, 100)
cursor_target:add({ x = 20, y = -10 })
```

## Operators

### `point + other -> Point` {#add-operator}

A new point, adding `x` to `x` and `y` to `y`.

- `point + rect` gives the rect moved by the point. See [Rect](./Rect#add).

### `point - other -> Point` {#subtract}

A new point, subtracting each coordinate.

```lua
local offset = output.area.target:center() - window.box.position:now()
```

### `point * other -> Point` {#multiply-point}

Multiplies `x` by `x` and `y` by `y`: `Point(2, 3) * Point(2, 2)` is `Point(4, 6)`.

### `point * number -> Point` {#multiply-number}

Both coordinates scaled by the number. `number * point` works too.

### `point / number -> Point` {#divide}

Both coordinates divided by the number.

### `-point -> Point` {#negate}

A new point with both coordinates negated.

```lua
local offset = Point(30, -12)
local undone = -offset
local half_way = offset / 2
```

### `point == other -> boolean` {#equals}

True only for the same point object. Two points made separately with the same `x` and `y` are not equal, so compare the coordinates.

```lua
local function same_place(a, b) return a.x == b.x and a.y == b.y end
```

### `point .. value -> string` {#concat}

The point as text joined with `value` turned into text, on either side: `"at " .. Point(1, 2)` is `"at Point { x: 1, y: 2 }"`.
