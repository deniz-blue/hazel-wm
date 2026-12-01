# Class `Color`

A colour with straight alpha, made with [`Color(...)`](./globals#color). Every channel is a number from 0 to 1.

- Wherever a colour is taken, a `"#rrggbb"` or `"#rrggbbaa"` string works too.
- Colour properties read back as an [Animated](./Animated). `:now()` gives a Color.
- Animations blend colours in OKLab, so a tween from red to green passes through yellow rather than brown.

```lua
local accent = Color("#88c0d0")
local dimmed = Color(accent.r, accent.g, accent.b, 0.4)
local next_hue = Color.hsv((select(1, accent:hsv()) + 30) % 360, 0.5, 0.8)
```

## Constructors

### `Color(hex: string) -> Color` {#hex}

From `"#rrggbb"` or `"#rrggbbaa"`. Without the alpha pair it is opaque.

**Errors** for any other format, `"#fff"` included.

### `Color(r: number, g: number, b: number, a: number?) -> Color` {#channels}

From channels between 0 and 1. `a` defaults to 1.

**Errors** for a channel outside 0 to 1.

### `Color.hsv(h: number, s: number, v: number, a: number?) -> Color` {#hsv-constructor}

From hue in degrees, saturation and value. `h` wraps, so 360 is red again.

**Errors** for `s`, `v` or `a` outside 0 to 1.

## Properties

### `color.r: number` <Badge type="info" text="read only" /> {#r}

Red, from 0 to 1.

### `color.g: number` <Badge type="info" text="read only" /> {#g}

Green, from 0 to 1.

### `color.b: number` <Badge type="info" text="read only" /> {#b}

Blue, from 0 to 1.

### `color.a: number` <Badge type="info" text="read only" /> {#a}

Alpha, from 0 (clear) to 1 (opaque).

## Methods

### `color:hsv() -> number, number, number` {#hsv}

Hue in degrees from 0 up to 360, then saturation and value from 0 to 1. A grey has hue 0.

## Operators

### `color == other -> boolean` {#equals}

True when all four channels match. `Color("#ff0000") == Color(1, 0, 0)` is true.

### `tostring(color) -> string` {#tostring}

The colour as `"#rrggbbaa"`, rounded to whole bytes.
