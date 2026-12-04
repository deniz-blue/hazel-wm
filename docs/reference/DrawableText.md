# Class `DrawableText` <Badge type="tip" text="storable in data" />

Text on one line, or several with `wrap`, made with [`DrawableText(spec)`](./Drawable#constructors).

Extends: [`Drawable`](./Drawable)

`DrawableText(spec)` takes the same fields by name: the ones below and the [shared ones](./Drawable#properties).

- The text's box is set like any drawable's. Without a `width` it is as wide as the text, and without a `height` as tall as its lines.
- The text sits at the top left of its box. [`align_x`](#align_x) and [`align_y`](#align_y) move it.
- A box with a width, from `width` or from `left` and `right` together, cuts wider text with an ellipsis ("…"), or with [`wrap`](#wrap) breaks it into lines.

A clock centred at the top of an output:

```lua
local clock = DrawableText({
	left = 0, right = 0, top = 8, align_x = "center",
	text = os.date("%H:%M"), font = { family = "monospace", size = 16 },
})
output.drawables:add(clock)
```

## Functions

### `DrawableText.measure(text: string, font: Font, width: number?, options: { wrap: boolean? }?) -> TextMetrics` {#measure}

The size `text` would have in a DrawableText with the same font and a box `width` wide. Use it to size a box around a label, or to see where wrapped text breaks.

- `font` is required. `{}` is the default font.
- Line breaks and tabs count as spaces. Text past 2048 characters is cut.
- Empty text has width 0 and the height of one line.
- With `width`, wider text is cut with an ellipsis ("…"). [`metrics.text`](./TextMetrics#text) holds what is left, and is empty when even the ellipsis doesn't fit.
- With `width` and `wrap = true`, the text breaks into lines instead: between words where it can, inside a word that is too wide on its own.

**Errors** without a `font`, and for a `font.file` that isn't a font.

A label cut to fit on a backing rectangle:

```lua
local font = { size = 13, weight = 600 }
local label = "a long window title that will not fit"
local metrics = DrawableText.measure(label, font, 120)
output.drawables = {
	DrawableRect({ left = 8, top = 8, width = math.ceil(metrics.width) + 12, height = math.ceil(metrics.height) + 6, radius = 4, color = "#3b4252" }),
	DrawableText({ left = 14, top = 11, text = metrics.text, font = font }),
}
```

Cache results for text that is measured often:

```lua
local measured = {}
local function measure(text, font, width)
	local key = font.size .. " " .. font.weight .. " " .. (width or "-") .. " " .. text
	local metrics = measured[key]
	if not metrics then
		metrics = DrawableText.measure(text, font, width, { wrap = true })
		measured[key] = metrics
	end
	return metrics
end
local lines = measure("two words", { size = 13, weight = 400 }, 40).text
```

## Properties

### `drawable.text: string` {#text}

What to show.

- Default: `""`.
- A number is turned into a string.
- Line breaks and tabs show as spaces. Text past 2048 characters is cut.

### `drawable.font: Font` {#font}

Family, file, size and weight. See [Font](./Font).

- Default: `{}`, 14 px sans-serif at weight 400.
- Setting it replaces the whole font, so fields left out go back to their defaults.
- It reads back as a new table. Changing that table changes nothing.

### `drawable.color: Color | string | Animated` {#color}

The text colour, a [`Color`](./Color) or `"#rrggbb"`/`"#rrggbbaa"`. Reads back as an [Animated](./Animated) of a Color.

- Default: `"#ffffffff"`, white.

### `drawable.wrap: boolean` {#wrap}

When the box has a width, breaks longer text into lines instead of cutting it, the same as [`DrawableText.measure`](#measure) with `wrap`.

- Default: false.
- When even the ellipsis doesn't fit, nothing is shown.

### `drawable.align_x: "left" | "center" | "right"` {#align_x}

Where each line sits across the box.

- Default: `"left"`.
- Without a box width the box is as wide as the longest line, so only shorter lines move.

### `drawable.align_y: "top" | "center" | "bottom"` {#align_y}

Where the lines sit, as one block, down the box.

- Default: `"top"`.
- Without a box height the box is as tall as the lines, so it changes nothing.

```lua
local badge = DrawableText{
	right = 8, top = 8, width = 48, height = 48, align_x = "center", align_y = "center",
	text = "3", font = { size = 20, weight = 700 },
}
```
