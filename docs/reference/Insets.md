# Class `Insets`

An amount for each of the four sides, in logical pixels, made with [`Insets(...)`](./globals#insets). A positive side moves inwards.

- Takes the place of four separate numbers in [`rect:inset`](./Rect#inset), the `inset` shorthand of a [drawable spec](./Drawable#shorthands), and [`layer.margin`](./Layer#margin).
- Animatable, like a Point or a Size. A table with any of `top`, `right`, `bottom` and `left` is taken as one.

```lua
local gap = Insets(8)
local tile = output:usable_area():inset(gap + Insets{ top = 24 })
window.drawables:add(DrawableRect{ inset = Insets(-2), z = -1, color = "#88c0d0" })
```

## Constructors

### `Insets(all: number) -> Insets` {#all}

The same amount on every side.

### `Insets(vertical: number, horizontal: number) -> Insets` {#vertical-horizontal}

`vertical` for top and bottom, `horizontal` for right and left.

### `Insets(top: number, right: number, bottom: number, left: number) -> Insets` {#sides}

Each side, in CSS order.

### `Insets(sides: table) -> Insets` {#table}

From a table with any of `top`, `right`, `bottom` and `left`. Missing sides are 0.

**Errors** for any other key, and for three numbers.

## Properties

### `insets.top: number` <Badge type="info" text="read only" /> {#top}

### `insets.right: number` <Badge type="info" text="read only" /> {#right}

### `insets.bottom: number` <Badge type="info" text="read only" /> {#bottom}

### `insets.left: number` <Badge type="info" text="read only" /> {#left}

## Operators

### `insets + other -> Insets` {#add}

A new Insets adding side to side.

### `insets - other -> Insets` {#subtract}

A new Insets subtracting side from side.

### `insets * number -> Insets` {#multiply}

Every side scaled by the number. `number * insets` works too.

### `insets == other -> boolean` {#equals}

True when all four sides match.
