# Class `OutputList`

The outputs Hazel draws to, as [`wm.outputs`](./Wm#outputs). [Ignored](./Output#ignored) outputs are listed too, last.

Implements: <ReferenceIcon page="ReadonlyList" /> [`ReadonlyList<Output>`](./ReadonlyList)

`pairs(wm.outputs)` goes over them by name.

```lua
for name, output in pairs(wm.outputs) do
	local size = output.size
	print(name, size.width .. "x" .. size.height)
end
```

## Methods

### `wm.outputs:name(name: string) -> Output?` {#name}

The output called `name`, such as `"eDP-1"` or `"winit"`. Use it to find an output again from a saved name.

- nil when there is none.

```lua
local saved_name = output.name
local same_output = wm.outputs:name(saved_name)
assert(same_output == output)
```

### `wm.outputs:under(point: Point) -> Output[]` {#under}

Every output whose [`area`](./Output#area) target contains `point`, in global coordinates.

- Empty when the point is outside every output.
- More than one where outputs overlap.

```lua
local output_under_pointer = wm.outputs:under(pointer.position:now())[1] or wm.outputs[1]
```

### `wm.outputs:add_virtual(name: string, size: Size) -> Output` {#add_virtual}

Adds an output with no monitor behind it. It is drawn like any other and fires [`added`](#added).

- It goes right of the rightmost output, at y 0.
- Its one mode is `size` at 60 Hz.
- Its [`properties`](./Output#output_properties) have make `"Hazel"` and model `"Virtual"`.
- On a tty it has no connector. Hazel ticks it 60 times a second, which is when apps on it are told to draw, and renders it on the GPU only when something captures it.
- Screen capture and streaming tools list it under `name`, like a monitor. The cursor is in the picture when the tool asks for it.
- Take a picture of it with [`wm:screenshot`](./Wm#screenshot) and remove it with [`output:remove()`](./Output#remove).

**Errors** for a size outside 1x1 to 16384x16384, and when an output called `name` already exists.

```lua
wm.input:on("key", function(event)
	if event.pressed and event.raw_key == Key.F9 and not wm.outputs:name("preview") then
		wm.outputs:add_virtual("preview", { width = 640, height = 480 })
	end
end)
```

## Events

Listen with `wm.outputs:on(name, fn)`, which returns a function that stops listening.

**Errors** for a name that isn't one of the events below.

### `"added" (output: Output)` {#added}

An output is ready to use.

- After each load of the config, it fires once for every output that already exists. Setting outputs up here covers the ones there at startup.
- Also fires for a new virtual output, and for one that stops being [ignored](./Output#ignored).

```lua
wm.outputs:on("added", function(added)
	local area, size = added.area(), added.size
	print(added.name .. " is " .. size.width .. "x" .. size.height .. " at " .. area.x .. ", " .. area.y)
end)
```

### `"changed" (output: Output)` {#changed}

The output's scale, area, transform, mode or [`powered`](./Output#powered) changed. Its `usable_area()` may have too.

- Setting `scale`, `area` or `transform` fires it straight away.
- Setting `mode` fires it once the new mode is in use: at once on a tty, and once the window has resized when nested.
- Resizing nested Hazel's window fires it too.

```lua
local last_area = {}
wm.outputs:on("changed", function(changed)
	local area = changed.area()
	local before = last_area[changed.name]
	if before and (before.x ~= area.x or before.y ~= area.y) then
		print(changed.name .. " moved by " .. (area.x - before.x) .. ", " .. (area.y - before.y))
	end
	last_area[changed.name] = area
end)
```

### `"removed" (output: Output)` {#removed}

The output is about to go. Its name, `area` and the windows on it can still be read, so move windows to another output here.

- After the handler, its layers are closed and its drawables dropped.
- Fires when an unplugged monitor has stayed away for the output's [`disconnect_delay`](./Output#disconnect_delay), when a virtual output is removed, and when an output becomes [ignored](./Output#ignored). An ignored output stays in the list with no area.

```lua
wm.outputs:on("removed", function(removed)
	local fallback
	for _, candidate in ipairs(wm.outputs:to_list()) do
		if candidate ~= removed and candidate.area then fallback = candidate break end
	end
	if not fallback then return end
	local from, to = removed.area(), fallback.area()
	for _, moved in ipairs(wm.windows:to_list()) do
		if from:contains(moved.box.position()) then
			moved.box.position = moved.box.position() - from.position + to.position
		end
	end
end)
```
