# Class `Point`

A position or an offset in logical pixels, made with [`Point(...)`](./globals#point-numbers). Unlike a Rect, a Point keeps fractions.

Wherever a Point is expected, a table with `x` and `y`, or with two numbers in a row, works too.

```lua
local area = output:usable_area()
local top_left = Point(area.x, area.y)
local inset_corner = top_left + Point(16, 16)
local halfway = (top_left + area:center()) * 0.5
```

## Properties

### `point.x: number` <Badge type="info" text="read only" /> {#x}

The horizontal position, growing to the right. Assigning to it raises an error; make a new point or use `point:add`.

### `point.y: number` <Badge type="info" text="read only" /> {#y}

The vertical position, growing downwards.

## Methods

### `point:add(other: Point) -> nil` {#add}

Adds `other` to this point in place. Every variable holding this point sees the change. Points read from properties, such as `window.box.position:now()`, are new each time, so changing one changes nothing else.

```lua
local cursor_target = Point(100, 100)
cursor_target:add({ x = 20, y = -10 })
```

## Operators

### `point + other -> Point` {#add-operator}

A new point, component by component. `point + rect` moves the rect instead and gives a [Rect](./Rect#add).

### `point - other -> Point` {#subtract}

A new point, component by component. The difference of two centres is the offset from one to the other:

```lua
local offset = output:area():center() - window.box.position:now()
```

### `point * other -> Point` {#multiply-point}

Both components multiplied: `Point(2, 3) * Point(2, 2)` is `Point(4, 6)`.

### `point * number -> Point` {#multiply-number}

Also `number * point`. Both components scaled by the number.

### `point == other -> boolean` {#equals}

True only when both sides are the same point. Two points with the same `x` and `y` made separately are not equal, so compare the components:

```lua
local function same_place(a, b) return a.x == b.x and a.y == b.y end
```
