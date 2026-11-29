# Class `Font`

How text looks, given as a plain table to [`Drawable.text`](./Drawable#font) and [`Text.measure`](./Text#measure). Fields left out take their defaults, so `{}` is 14 px sans-serif at weight 400.

A font has a `family` or a `file`, not both; giving both raises, and so does a field that is not one of the four.

```lua
local title_font = { family = "sans-serif", size = 13, weight = 600 }
local clock_font = { family = "monospace", size = 16 }
local metrics = Text.measure("12:00", clock_font)
```

## Properties

### `font.family: string?` {#family}

A font family name, such as `"Inter"` or `"JetBrains Mono"`, or one of `"sans-serif"`, `"serif"` and `"monospace"`, which pick the system's default for that style. The default is `"sans-serif"`. Characters the family does not have come from other installed fonts.

### `font.file: string?` {#file}

The path of a font file, used instead of a family. The file is read the first time it is used. A path that is not a font makes `Text.measure` raise, and a text drawable with it draws nothing.

### `font.size: number?` {#size}

In logical pixels, so text keeps its size on a scaled output and is drawn sharp at that scale. Above 0 and at most 1024; the default is 14.

### `font.weight: integer?` {#weight}

1 to 1000, rounded to a whole number; the default is 400. 400 is regular and 700 is bold. A family without that weight uses its nearest one.
