# Class `Size`

A width and a height in logical pixels.

- There is no `Size(...)` constructor. Where a Size is expected, pass a table with `width` and `height`, or two numbers in a row.

**Errors** when a width or height passed in is negative or NaN.

```lua
local size = window.size
if size then
	print("app drew " .. size.width .. "x" .. size.height)
end
local square = Rect(Point(0, 0), { width = 300, height = 300 })
```

## Properties

### `size.width: number` <Badge type="info" text="read only" /> {#width}

Never negative.

### `size.height: number` <Badge type="info" text="read only" /> {#height}

Never negative.

## Operators

### `size .. value -> string` {#concat}

The size as text joined with `value` turned into text, on either side: `"app drew " .. window.size` gives `"app drew Size { width: 800, height: 600 }"`.
