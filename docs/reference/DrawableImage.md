# Class `DrawableImage` <Badge type="tip" text="storable in data" />

A PNG or SVG file, made with [`DrawableImage`](./Drawable#constructors).

Extends: [`Drawable`](./Drawable)

`DrawableImage(spec)` takes the same fields by name: the ones below and the [shared ones](./Drawable#properties).

- `path` is required.
- Without a `width` or `height`, the image keeps its own size on that axis: a PNG its pixel size, an SVG its `width` and `height`, or its `viewBox` when it has none.

A logo in the bottom-right corner of an output:

```lua
local logo = DrawableImage({
	path = "/usr/share/pixmaps/archlinux-logo.png",
	right = 16, bottom = 16, width = 64, height = 64, fit = "contain",
})
output.drawables:add(logo)
```

## Properties

### `drawable.path: string` {#path}

The PNG or SVG file to show, told apart by the `.svg` extension. A relative path is from the config directory.

- Setting it reads the file straight away.
- A change to the file on disk (a new modification time or size) shows after the next reload, or the next time `path` is set. A drawable [kept in data](./Drawable#reloading) holds on to its picture until you set `path` again.

**Errors** when the file is missing or isn't a readable PNG or SVG, naming the path. The drawable keeps its old image.

An SVG is drawn sharp at the size it is shown: its box after [`fit`](#fit), times the output scale, so it stays crisp through a size animation and on a scaled output. It is drawn again whenever that size or [`current_color`](#current_color) changes, which costs little for a small icon and more for a large, detailed one. Text in an SVG uses the fonts installed on the system, which Hazel loads the first time it opens an SVG that has any.

### `drawable.fit: "stretch" | "contain" | "cover"` {#fit}

How the image fills its box.

- Default: `"stretch"`.
- `"stretch"`: the whole image, squeezed to the box.
- `"contain"`: the whole image as large as fits, placed by [`align`](#align).
- `"cover"`: fills the box, cropping the image to it. [`align`](#align) picks which part stays.

### `drawable.align: Point | Animated` {#align}

Where the image sits in its box when `fit` leaves room, or which part stays when it crops: `Point(0, 0)` is the top left, `Point(1, 1)` the bottom right.

- Default: `Point(0.5, 0.5)`, the middle.
- Reads back as an [Animated](./Animated) of a [Point](./Point).

### `drawable.current_color: Color | string | Animated` {#current_color}

The colour an SVG's `currentColor` takes: `fill="currentColor"`, `stroke="currentColor"` and the like. A [Color](./Color) or `"#rrggbb"`/`"#rrggbbaa"`. Reads back as an [Animated](./Animated) of a Color.

- Default: `"#000000"`, opaque black, which is what an SVG gets with no colour set.
- Has no effect on a PNG.
- It sets the `color` of the SVG's root element. A shape that sets its own `color` keeps it.

A cursor that follows a theme colour and fades to another:

```lua
local arrow = DrawableImage({ path = "cursor-arrow.svg", width = 32, height = 32, current_color = "#2e1065" })
arrow.current_color = Animated.tween("#f5c2e7", 200)
```
