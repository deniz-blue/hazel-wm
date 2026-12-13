# Class `DrawableImage` <Badge type="tip" text="storable in data" />

A PNG file, made with [`DrawableImage`](./Drawable#constructors).

Extends: [`Drawable`](./Drawable)

`DrawableImage(spec)` takes the same fields by name: the ones below and the [shared ones](./Drawable#properties).

- `path` is required.
- Without a `width` or `height`, the image keeps its own pixel size on that axis.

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

The PNG file to show. A relative path is from the config directory.

- Setting it reads the file straight away.
- A change to the file on disk (a new modification time or size) shows after the next reload, or the next time `path` is set. A drawable [kept in data](./Drawable#reloading) holds on to its picture until you set `path` again.

**Errors** when the file is missing or isn't a readable PNG, naming the path. The drawable keeps its old image.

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
