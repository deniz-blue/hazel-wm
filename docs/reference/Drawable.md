# Class `Drawable`

Something Hazel draws for the config: a rectangle, a line of text, a PNG image or a picture of a window.

A drawable is a value. Making one draws nothing; it is drawn in every [DrawableList](./DrawableList) it is in, placed against that list's window, output, cursor or the desktop. The same drawable can be in several lists, and setting a field changes it everywhere it is drawn. Two variables holding the same drawable are equal with `==`.

This puts a frame and a title bar on a window, the way `test/windower.lua` does. Both follow the window as it moves and resizes, animated or not, because they are anchored to its edges:

```lua
local frame = Drawable.rect({
	left = -2, right = -2, top = -28, bottom = -2,
	z = -1, radius = 8, fill = "#2e3440",
})
local title = Drawable.text({
	left = 10, right = 10, top = -22,
	text = window.title or "", font = { size = 13, weight = 600 }, color = "#eceff4",
	max_width = 400,
})
window.drawables:add(frame)
window.drawables:add(title)
window:on("title_changed", function(changed) title.text = changed.title or "" end)
window:on("focus", function(_, _, focused)
	frame.fill = Anim.tween(focused and "#5e81ac" or "#2e3440", 150)
end)
```

## Functions

`spec` sets fields by name, as if each were assigned after making the drawable. A field that does not exist, or that belongs to another kind, raises with the list of fields the kind has; so does `kind`.

### `Drawable.rect(spec: table?) -> Drawable` {#rect}

A rectangle with an optional fill, rounded corners and a border. With no spec it has no size and no fill, so it draws nothing until its anchors and `fill` or `border_width` are set.

### `Drawable.text(spec: table?) -> Drawable` {#text}

One line of text, or several with `wrap`. White 14 px sans-serif by default.

### `Drawable.image(spec: table) -> Drawable` {#image}

A PNG file. `spec.path` is required, and the file is read straight away: a missing file, or one that is not a readable PNG, raises with its path.

```lua
local logo = Drawable.image({ path = "/usr/share/pixmaps/archlinux-logo.png", right = 16, bottom = 16, width = 64, height = 64, fit = "contain" })
output.drawables:add(logo)
output.drawables:remove(logo)
```

### `Drawable.window(spec: table) -> Drawable` {#window}

A live picture of a window. `spec.window` is required. Use it for previews, overviews and switchers; `test/map.lua` builds its overview from these.

```lua
local preview = Drawable.window({ window = other, right = 16, top = 16, width = 320, height = 200, fit = "contain", layer = "overlay" })
output.drawables:add(preview)
output.drawables:remove(preview)
```

## Properties

Fields marked Animated take a plain value or an [Animated](./Animated) one (`Anim.spring`, `Anim.tween` and the rest) and read back as an Animated, the same as `window.box`. A new Animated starts from where the field is drawn now, with its current speed, so interrupting one animation with another carries on smoothly. Animated offsets and sizes are drawn rounded to whole logical pixels, and colours move through OKLab. The other fields take and give plain values.

Colours are `"#rrggbb"` or `"#rrggbbaa"`.

### `drawable.kind: "rect" | "text" | "image" | "window"` <Badge type="info" text="read only" /> {#kind}

Which function made it. A drawable cannot change kind; make a new one instead.

### `drawable.left: integer?` {#left}

Animated. Distance in from the parent's left edge; negative goes outside it. With `right` and `width` it places the drawable across its parent, the way CSS absolute positioning does:

- `left` and `right`: stretched between the two edges.
- `left` and `width`, or `right` and `width`: pinned to that side.
- `width` alone: at the left edge.
- `left` or `right` alone: the drawable's own width, which is 0 for a rect, the PNG's width for an image, the window's width for a window picture and the text's width for text.

Setting the third while two are set raises; set one to nil first. nil or false clears an anchor. Offsets are -16384 to 16384 and are rounded to whole pixels.

```lua
local underline = Drawable.rect({ left = 0, right = 0, bottom = -3, height = 2, fill = "#88c0d0" })
window.drawables:add(underline)
underline.right = nil
underline.width = Anim.spring(120)
window.drawables:remove(underline)
```

### `drawable.right: integer?` {#right}

Animated. Distance in from the parent's right edge, as `left` is from the left. A drawable in [`wm.drawables`](./DrawableList) cannot use it, since the desktop has no right edge; setting it there raises.

### `drawable.width: integer?` {#width}

Animated. 0 to 16384. On text, it is the box the text is aligned in, not a limit; see [`align`](#align).

### `drawable.top: integer?` {#top}

Animated. The same as `left`, down the parent.

### `drawable.bottom: integer?` {#bottom}

Animated. The same as `right`, down the parent. Not in `wm.drawables`. Text takes `top` or `bottom` but not both.

### `drawable.height: integer?` {#height}

Animated. 0 to 16384. Text has no `height`: its height comes from its lines.

### `drawable.z: integer` {#z}

Order within the list: higher is in front, default 0. Drawables with equal z keep their list order, later in front. In a window's list, z below 0 is behind the window and 0 or more is in front of it and below its popups. In `wm.drawables`, below 0 is behind every window.

### `drawable.layer: "background" | "bottom" | "top" | "overlay" | nil` {#layer}

Only used in an output's list, where nil means `"top"`. Front to back the order is: overlay, fullscreen windows, top, other windows, bottom, background. Within one name, layer-shell surfaces are in front of drawables. Use `"overlay"` for something that must cover fullscreen windows too, and `"background"` for a wallpaper.

### `drawable.visible: boolean` {#visible}

Default true. A hidden drawable keeps its place in its lists, so showing it again needs no re-adding.

## Rect properties

### `drawable.fill: string?` {#fill}

Animated colour. nil or false for no fill, the default.

### `drawable.radius: integer` {#radius}

Animated. Corner radius, default 0, clamped to half the shorter side when drawn.

### `drawable.border_width: integer` {#border_width}

Animated. 0 to 4096, default 0. The border is drawn inside the rectangle, so it does not change its size.

### `drawable.border_color: string` {#border_color}

Animated colour, default black.

```lua
local focus_ring = Drawable.rect({ left = -3, right = -3, top = -3, bottom = -3, radius = 10, border_width = 3, border_color = "#ebcb8b00" })
window.drawables:add(focus_ring)
focus_ring.border_color = Anim.tween("#ebcb8bff", 200)
window.drawables:remove(focus_ring)
```

## Text properties

### `drawable.text: string` {#text_field}

What to show. A number is turned into a string. Line breaks and tabs show as spaces, and text past 2048 characters is cut.

### `drawable.font: Font` {#font}

Family, file, size and weight; see [Font](./Font). Setting it replaces the whole font, so fields left out go back to their defaults. It reads back as a new table, and changing that table changes nothing.

### `drawable.color: string` {#color}

Animated colour, default white.

### `drawable.max_width: integer?` {#max_width}

Text wider than this is cut with an ellipsis ("…"), or with `wrap` broken into lines. 0 to 16384; nil, the default, never cuts. When even the ellipsis does not fit, nothing is shown.

### `drawable.wrap: boolean` {#wrap}

Default false. With `max_width` set, longer text breaks into lines, the way [`Text.measure`](./Text#measure) does with `wrap`, instead of being cut.

### `drawable.align: "left" | "center" | "right"` {#align}

Where the text sits in its box, and wrapped lines against each other. Default `"left"`. The box is `width`, or both `left` and `right`. Text wider than its box spills out of it, so set `max_width` to cut or wrap it.

```lua
local clock = Drawable.text({ left = 0, right = 0, top = 8, align = "center", font = { family = "monospace", size = 16 } })
output.drawables:add(clock)
clock.text = os.date("%H:%M")
output.drawables:remove(clock)
```

## Image properties

### `drawable.path: string` {#path}

A PNG file. A relative path is from the config directory. Setting it reads the file then and there: a file that is missing or is not a readable PNG raises naming the path, and the drawable keeps its old image. Each path is decoded once and shared by every image drawable that uses it, until the next reload reads files again.

The box is set by the anchors as a rect's is. Without a width or height, the image keeps its own size in pixels on that axis.

### `drawable.fit: "stretch" | "contain" | "cover"` {#fit}

How an image or a window picture fills its box. Default `"stretch"`.

- `"stretch"`: the whole picture, squeezed to the box.
- `"contain"`: the whole picture as large as fits, centred.
- `"cover"`: fills the box, cropping the picture's centre to it.

## Window properties

### `drawable.window: Window?` {#window_field}

The window shown: a copy of its surface and subsurfaces, scaled into the box. Without a width or height, the box takes the window's own size on that axis.

The copy is only drawn. It takes no pointer or keyboard input, and the window itself is drawn as usual unless its `box.visible` is false. A window that is only shown through a visible window drawable in a drawn list still gets frame callbacks, so a hidden window's picture keeps updating.

When the window closes, `window` reads nil and the drawable keeps showing the last frame. That frame is let go when the drawable is in no list any more or `window` is set again. Setting it to nil shows nothing.

### `drawable.popups: boolean` {#popups}

Default false. When true, the window's popups are drawn on top of the picture.

## Drawing

The parent's box is read every frame, so a drawable anchored to a window that springs follows it without being updated. Drawables are drawn into pixels at the output's scale, so they stay sharp at fractional scales.

Some things are cheap and some are not:

- A rect's corners are drawn once and its sides and middle are solid colour, so a rect that changes size draws nothing new until its radius, border or colours change.
- Text is laid out again only when one of its own fields changes, which an animating colour does every frame.
- An image is uploaded once per list it is in and scaled when drawn, so it is not redrawn as its box moves or resizes.
