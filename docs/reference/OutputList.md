# Class `OutputList`

The outputs Hazel draws to, as [`wm.outputs`](./Wm).

Implements: [`List<Output>`](./List)

```lua
for name, output in pairs(wm.outputs) do
	local area = output:area()
	print(name, area.width .. "x" .. area.height)
end
```

## Methods

### `wm.outputs:name(name: string) -> Output?` {#name}

The output called `name`, such as `"eDP-1"` or `"winit"`, or nil when there is none. Use it to find an output again from a name you saved, since an Output handle stops answering once its output is gone.

```lua
local saved_name = output.name
local same_output = wm.outputs:name(saved_name)
assert(same_output == output)
```

### `wm.outputs:under(point: Point) -> Output[]` {#under}

Every output whose area contains `point`, in global coordinates. The table is empty when the point is between or outside the outputs, and holds more than one output where outputs overlap.

```lua
local output_under_pointer = wm.outputs:under(pointer:position())[1] or wm.outputs:get(1)
```

### `wm.outputs:add_virtual(name: string, size: Size) -> Output` {#add_virtual}

Adds an output with no monitor behind it, drawn by the same renderer as the others. It goes right of the rightmost output, at y 0, with a 60 Hz mode of `size`, and fires [`added`](#added). Its `properties` read make `"Hazel"` and model `"Virtual"`.

It works only under the nested (winit) backend; the tty backend raises. `size` must be 1x1 to 16384x16384, and an output called `name` must not exist yet. A virtual output can be shot with `wm:screenshot(path, output)`, and taken away with [`output:remove()`](./Output#remove).

```lua
wm.input:on("key", function(event)
	if event.state == "Pressed" and event.raw_key == Key.F9 and not wm.outputs:name("preview") then
		wm.outputs:add_virtual("preview", { width = 640, height = 480 })
	end
end)
```

## Events

Listen with `wm.outputs:on(name, fn)`; it returns a function that stops listening.

### `"added" (output: Output)` {#added}

An output is there to be used. After the config loads, and after each reload, it fires once for every output that already exists, so a script that sets up outputs in this handler covers the outputs at startup too. It also fires when a virtual output is added.

```lua
wm.outputs:on("added", function(added)
	local area = added:area()
	print(added.name .. " is " .. area.width .. "x" .. area.height .. " at " .. area.x .. ", " .. area.y)
end)
```

### `"changed" (output: Output)` {#changed}

The output's scale, position, transform or mode changed, so its `area()` and `usable_area()` may have too. Setting `output.scale`, `output.position` or `output.transform` fires it straight away. Setting `output.mode` fires it once the new mode is in use: at once on a tty, and when the host window has taken the new size under the nested backend. Resizing the nested Hazel's window fires it too.

```lua
local last_area = {}
wm.outputs:on("changed", function(changed)
	local area = changed:area()
	local before = last_area[changed.name]
	if before and (before.x ~= area.x or before.y ~= area.y) then
		print(changed.name .. " moved by " .. (area.x - before.x) .. ", " .. (area.y - before.y))
	end
	last_area[changed.name] = area
end)
```

### `"removed" (output: Output)` {#removed}

The output is about to go. The handler runs before it is taken away, so its name, `area()` and the windows on it can still be read, and windows can be moved to another output from here. After the handler, the output's layer surfaces are closed and its drawables are dropped.

Only virtual outputs are removed today: the tty backend does not handle unplugging.

```lua
wm.outputs:on("removed", function(removed)
	local fallback
	for _, candidate in ipairs(wm.outputs:all()) do
		if candidate ~= removed then fallback = candidate break end
	end
	if not fallback then return end
	local from, to = removed:area(), fallback:area()
	for _, moved in ipairs(wm.windows:all()) do
		if from:contains(moved.box.position:target()) then
			moved.box.position = moved.box.position:target() - Point(from.x, from.y) + Point(to.x, to.y)
		end
	end
end)
```
