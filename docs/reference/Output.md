# Class `Output`

A monitor, the nested Hazel's window, or a virtual output, from [`wm.outputs`](./OutputList).

An Output is a handle. Once its output is gone, every property reads nil, `area()` and `usable_area()` return nil, `modes()` returns an empty table, and setting a property does nothing and raises nothing. Two handles to the same output are equal with `==`.

## Properties

### `output.name: string` <Badge type="info" text="read only" /> {#name}

The connector name, such as `"eDP-1"` or `"HDMI-A-1"`, `"winit"` for the nested Hazel's window, or the name a virtual output was given. It stays the same for as long as the output exists, so it is the key to save per-output settings under.

### `output.description: string` <Badge type="info" text="read only" /> {#description}

A longer name for people, `"make - model - name"`, such as `"Hazel - Virtual - preview"`.

### `output.properties: table` <Badge type="info" text="read only" /> {#output_properties}

What the monitor says about itself: `make` and `model` strings, `size` (a Size in millimetres, 0x0 when unknown) and `subpixel`, the subpixel layout's name, such as `"Unknown"` or `"HorizontalRgb"`. A virtual output has make `"Hazel"` and model `"Virtual"`.

### `output.mode: OutputMode?` {#mode}

The mode in use. Assign one of [`output:modes()`](#modes), or a table with `size` and an optional `refresh`, to switch to it. On a tty the closest match is used: the same size, the same refresh if one is given, and otherwise the highest refresh at that size, and a size the monitor does not have raises. Under the nested backend, the size asks the host to resize Hazel's window, and the mode changes when it does.

[`changed`](./OutputList#changed) fires once the new mode is in use.

```lua
local function use_highest_refresh(target)
	local best
	for _, mode in ipairs(target:modes()) do
		if mode.size.width == target:size().width and mode.size.height == target:size().height
			and (not best or mode.refresh > best.refresh) then
			best = mode
		end
	end
	if best and not best.current then target.mode = best end
end
wm.outputs:on("added", use_highest_refresh)
```

### `output.transform: "normal" | "90" | "180" | "270" | "flipped" | "flipped_90" | "flipped_180" | "flipped_270"` {#transform}

How the picture is turned for a rotated or mirrored monitor. Assigning another name turns it and fires `changed`; a name not in the list raises with the valid ones. With `"90"`, `"270"`, `"flipped_90"` or `"flipped_270"` the output's area swaps its width and height.

### `output.position: Point` {#position}

The output's top-left corner in the global layout, the coordinates windows are placed in. Assigning a Point moves it there, rounded to whole pixels, and fires `changed`. Outputs are not moved apart for you, so leaving two overlapping makes both show the same part of the layout.

```lua
local function place_side_by_side()
	local x = 0
	for _, placed in ipairs(wm.outputs:all()) do
		placed.position = Point(x, 0)
		x = x + placed:area().width
	end
end
place_side_by_side()
```

### `output.scale: number` {#scale}

How many physical pixels one logical pixel takes. Assigning it changes the output's logical size, tells clients on it the new preferred scale, and fires `changed`. It must be between 0.25 and 8; anything else raises. Fractional scales such as 1.25 or 1.5 work.

### `output.drawables: DrawableList` {#drawables}

Drawables drawn on this output, placed against `output:area()` (not the usable area), so `left = 0, right = 0, top = 0, bottom = 0` covers the whole output. Each drawable's `layer` decides where it goes among the layer surfaces and windows; see [Drawable layer](./Drawable#layer). The list is dropped when the output goes, and adding to the list of an output that is gone raises.

```lua
local dimmer = Drawable.rect({ left = 0, right = 0, top = 0, bottom = 0, fill = "#00000060", layer = "overlay" })
output.drawables:add(dimmer)
output.drawables:remove(dimmer)
```

## Methods

### `output:modes() -> OutputMode[]` {#modes}

Every mode the output offers, as a new table each call. Under the nested backend there is a single mode, the window's current size.

### `output:size() -> Size?` {#size}

The size of the current mode, in physical pixels. nil when there is no mode or the output is gone.

### `output:area() -> Rect?` {#area}

The output's place in the global layout: `position`, and the mode's size divided by the scale (rounded up) and turned by the transform. A 2560x1440 mode at scale 1.5 gives a 1707x960 area. A fullscreen window usually takes this whole box.

### `output:usable_area() -> Rect?` {#usable_area}

`area()` without the strips that layer surfaces such as bars keep for themselves with an exclusive zone. Place windows inside it so bars don't cover them. It is what you get by subtracting each layer's `exclusive_zone`, plus its margin on that edge, from the area of [`wm.layers:on_output(name)`](./LayerList).

```lua
local function maximize_on(target_window, target_output)
	local usable = target_output:usable_area()
	target_window.box.position = Anim.spring(Point(usable.x, usable.y))
	target_window:request_size({ width = usable.width, height = usable.height })
end
```

### `output:remove() -> nil` {#remove}

Takes a virtual output away. [`removed`](./OutputList#removed) fires first, then its layer surfaces are closed and its drawables dropped. Calling it on any other output raises; calling it on one already gone does nothing.

```lua
local preview = wm.outputs:name("preview")
if preview then preview:remove() end
```
