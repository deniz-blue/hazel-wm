# Class `TextMetrics`

The size of laid-out text, from [`Text.measure`](./Text#measure). It is a plain table.

```lua
local metrics = Text.measure("Hazel", { size = 20 })
local centred_left = (output:area().width - metrics.width) / 2
```

## Properties

### `metrics.width: number` {#width}

The width of the widest line, in logical pixels. Not rounded: use `math.ceil` for a box that holds it.

### `metrics.height: number` {#height}

The height of every line together; one line's height when the text does not wrap, including empty text.

### `metrics.baseline: number` {#baseline}

From the top of the text to the first line's baseline. Use it to line text up with other text of another size, or to draw an underline.

### `metrics.text: string` {#text}

What would be drawn: the text after the ellipsis cut, or with a line break (`"\n"`) where wrapped text breaks. Without `max_width` it is the text as given, with line breaks and tabs turned into spaces.
