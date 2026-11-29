# Class `Size`

A width and a height in logical pixels. There is no `Size(...)` constructor: where a Size is expected, pass a table with `width` and `height`, or two numbers in a row.

```lua
local size = window.size
if size then
	print("committed " .. size.width .. "x" .. size.height)
end
local square = Rect(Point(0, 0), { width = 300, height = 300 })
```

A negative or NaN width or height raises an error wherever a Size is read.

## Properties

### `size.width: number` <Badge type="info" text="read only" /> {#width}

Never negative. Sizes the app committed, such as `window.size`, are whole numbers. Animated sizes in between can be fractional.

### `size.height: number` <Badge type="info" text="read only" /> {#height}

Never negative.
