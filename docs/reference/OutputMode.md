# Class `OutputMode`

One resolution and refresh rate an output can run at, from [`output:modes()`](./Output#modes) or [`output.mode`](./Output#mode).

A mode is a plain table, made fresh on each read, so changing its fields changes nothing. To switch modes, assign a mode (or a table with `size` and an optional `refresh`) to `output.mode`.

```lua
for _, mode in ipairs(output:modes()) do
	print(mode.size.width .. "x" .. mode.size.height .. " at " .. mode.refresh / 1000 .. " Hz"
		.. (mode.current and " (current)" or "") .. (mode.preferred and " (preferred)" or ""))
end
```

## Properties

### `mode.size: Size` {#size}

The resolution in physical pixels.

### `mode.refresh: number` {#refresh}

The refresh rate in millihertz: 60000 is 60 Hz, 143998 is just under 144 Hz. When assigning a table to `output.mode` on a tty, leaving `refresh` out (or 0) takes the highest refresh at that size.

### `mode.current: boolean` {#current}

True for the mode the output is using now.

### `mode.preferred: boolean` {#preferred}

True for the mode the monitor asks for, usually its native resolution. Under the nested backend and on a virtual output, the one mode is both current and preferred.
