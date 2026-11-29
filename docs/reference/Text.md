# Class `Text`

Text layout without drawing, as the global table `Text`.

## Functions

### `Text.measure(text: string, font: Font, max_width: number?, options: { wrap: boolean? }?) -> TextMetrics` {#measure}

Lays `text` out the way a [text drawable](./Drawable#text) with the same font would, at scale 1, and returns its size without drawing it. Use it to size a box around a label, or to see where wrapped text will break.

`font` is required; pass `{}` for the default font. Line breaks and tabs count as spaces, and text past 2048 characters is cut. Empty text has width 0 and the height of one line.

With `max_width`, text wider than it is cut with an ellipsis ("…") until it fits, and `metrics.text` holds what is left. When even the ellipsis does not fit, `metrics.text` is empty. With `wrap = true` the text is broken into lines no wider than `max_width` instead: between words where it can, and inside a word that is wider than `max_width` on its own.

A `font.file` that is not a font raises here, where a text drawable would draw nothing.

```lua
local font = { size = 13, weight = 600 }
local label = "a long window title that will not fit"
local metrics = Text.measure(label, font, 120)
local backing = Drawable.rect({ left = 8, top = 8, width = math.ceil(metrics.width) + 12, height = math.ceil(metrics.height) + 6, radius = 4, fill = "#3b4252" })
local shown = Drawable.text({ left = 14, top = 11, text = metrics.text, font = font })
output.drawables:add(backing)
output.drawables:add(shown)
output.drawables:remove(backing)
output.drawables:remove(shown)
```

This is how `test/map.lua` wraps a label and caches the result, since measuring shapes the text each time:

```lua
local measured = {}
local function measure(text, font, max_width)
	local key = font.size .. " " .. font.weight .. " " .. (max_width or "-") .. " " .. text
	local metrics = measured[key]
	if not metrics then
		metrics = Text.measure(text, font, max_width, { wrap = true })
		measured[key] = metrics
	end
	return metrics
end
local lines = measure("two words", { size = 13, weight = 400 }, 40).text
```
