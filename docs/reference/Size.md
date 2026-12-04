# Class `Size` <Badge type="tip" text="storable in data" />

A width and a height in logical pixels.

- Where a Size is expected, a table with `width` and `height`, or two numbers in a row, works too.

**Errors** when a width or height passed in is negative or NaN, and when arithmetic gives one.

```lua
local size = window.size
if size then
	print("app drew " .. size.width .. "x" .. size.height)
end
local square = Rect(Point(0, 0), Size(300, 300))
```

## Constructors

### `Size(width: number, height: number) -> Size` {#new}

## Properties

### `size.width: number` <Badge type="info" text="read only" /> {#width}

Never negative.

### `size.height: number` <Badge type="info" text="read only" /> {#height}

Never negative.

## Operators

### `size + other -> Size` {#add}

A new size, adding `width` to `width` and `height` to `height`.

### `size - other -> Size` {#subtract}

A new size, subtracting each side.

**Errors** when either side would go below 0.

```lua
local inner = output.area.size - Size(16, 16)
```

### `size * number -> Size` {#multiply}

Both sides scaled by the number. `number * size` works too.

**Errors** for a negative number, and when the other side isn't a number.

### `size / number -> Size` {#divide}

Both sides divided by the number.

**Errors** for a negative number.

### `size .. value -> string` {#concat}

The size as text joined with `value` turned into text, on either side: `"app drew " .. window.size` gives `"app drew Size { width: 800, height: 600 }"`.
