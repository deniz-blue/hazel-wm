# Class `Output`

A monitor, nested Hazel's window, or a virtual output, from [`wm.outputs`](./OutputList).

Two handles to the same output are equal with `==`.

Once the output is gone:

- every property reads nil, and `area()`, `usable_area()` and `size()` return nil
- `modes()` returns an empty table
- setting `mode`, `transform`, `position`, `scale`, `ignored` or `powered` does nothing
- assigning or adding to `drawables` raises an error

## Properties

### `output.data: table` <Badge type="info" text="read only" /> {#data}

A table that belongs to this output. It [survives reloads](./Wm#data).

- It goes when the output is unplugged or a virtual output is removed. A [`removed`](./OutputList#removed) handler can still read it. An [ignored](#ignored) output keeps it.
- A monitor plugged in again starts empty. Keep what should outlive that in [`wm.data`](./Wm#data), under the output's name.

### `output.name: string` <Badge type="info" text="read only" /> {#name}

The connector name, such as `"eDP-1"` or `"HDMI-A-1"`. Nested Hazel's window is `"winit"`, and a virtual output has the name it was given.

- It doesn't change while the output exists.

### `output.description: string` <Badge type="info" text="read only" /> {#description}

A longer name for people, such as `"Hazel - Virtual - preview"`.

### `output.properties: table` <Badge type="info" text="read only" /> {#output_properties}

What the monitor says about itself, in a new table each read. On a tty it comes from the monitor's EDID. Anything the monitor leaves out is nil.

- `make`: the maker, such as `"Samsung Electric Company"`, or its three-letter code when the system has no name for it.
- `model`: the product name, or a product code such as `"0x1614"` when the monitor has no name.
- `serial_number`: a string. Many laptop panels have none.
- `manufacture_year`: an integer.
- `size`: a Size in millimetres.
- `subpixel`: the subpixel layout, such as `"HorizontalRgb"`.
- `refresh_range`: `min` and `max`, the vertical rates the monitor accepts, in millihertz like [`mode.refresh`](./OutputMode#refresh). It doesn't say that the monitor does variable refresh.
- `hdr`: only on a monitor that takes HDR. `pq` and `hlg` say which transfer functions it takes. `max_luminance`, `max_frame_average_luminance` and `min_luminance` are in cd/m², each nil when not given. Hazel itself doesn't draw in HDR.

Nested Hazel's window has make `"Smithay"` and model `"Winit"`, a virtual output `"Hazel"` and `"Virtual"`. Neither has any of the others.

```lua
wm.outputs:on("added", function(output)
	local monitor = output.properties
	local identity = monitor.serial_number and (monitor.model .. " " .. monitor.serial_number) or output.name
	print(output.name, "is", identity)
end)
```

### `output.mode: OutputMode?` {#mode}

The mode in use. Assign one of [`output.modes`](#modes), or a table with `size` and an optional `refresh`, to switch.

- On a tty it takes the mode with that size and refresh. Without a refresh, the highest one at that size.
- Under the nested backend it asks the host to resize Hazel's window. The mode changes when the window does.
- [`changed`](./OutputList#changed) fires once the new mode is in use.

**Errors** on a tty when the monitor has no mode of that size and refresh. Under the nested backend, for a size outside 1x1 to 16384x16384.

```lua
local function use_highest_refresh(target)
	local best
	for _, mode in ipairs(target.modes) do
		if mode.size.width == target.size.width and mode.size.height == target.size.height
			and (not best or mode.refresh > best.refresh) then
			best = mode
		end
	end
	if best and not best.current then target.mode = best end
end
wm.outputs:on("added", use_highest_refresh)
```

### `output.transform: "normal" | "90" | "180" | "270" | "flipped" | "flipped_90" | "flipped_180" | "flipped_270"` {#transform}

How the picture is turned for a rotated or mirrored monitor. Assigning it fires `changed`.

- `"90"`, `"270"`, `"flipped_90"` and `"flipped_270"` swap the width and height of [`area()`](#area).

**Errors** for any other name. The message lists the valid ones.

### `output.position: Point | Animated` {#position}

The output's top-left corner in global coordinates, the ones windows are placed in. Assigning it moves the output and fires `changed`. Reads back as an [Animated](./Animated): read `.target` for the point.

- Outputs aren't moved apart for you. Two that overlap show the same part of the layout.
- With an Animated, the output slides: each frame it shows the part of the layout at the animated position, so windows move across the screen. A plain Point moves it at once.
- Apps, [`area`](#area) and `changed` get the target once, when it is assigned, not each frame. Panels and other layer surfaces stay where they are on the screen.
- While it slides, pointers on it move with it, so the cursor stays at the same spot on the screen and what is under it changes. Apps get that as pointer motion. Your `pointer_move` handlers don't.
- A reload keeps a running animation. Moving the output from outside, with `wlr-randr` for example, stops it.

```lua
local output = wm.outputs:get(1)
local cell = output.position.target
output.position = Animated.spring(cell + Point(output.area.width, 0))
```

```lua
local function place_side_by_side()
	local x = 0
	for _, placed in ipairs(wm.outputs:all()) do
		placed.position = Point(x, 0)
		x = x + placed.area.width
	end
end
place_side_by_side()
```

### `output.scale: number` {#scale}

How many physical pixels make one logical pixel. Fractions such as 1.25 or 1.5 work.

- Assigning it changes the size of [`area()`](#area) and fires `changed`. Apps on the output are told the new scale.

**Errors** outside 0.25 to 8.

### `output.ignored: boolean` {#ignored}

True takes the output out of the layout, as if it were unplugged, while it stays in [`wm.outputs`](./OutputList).

- Default: false. A reload keeps it.
- Setting it to true fires [`removed`](./OutputList#removed) first, so the same handler that moves windows off an unplugged monitor moves them off this one. Then its layers are closed, its drawables dropped, apps lose its `wl_output`, and the monitor is switched off.
- While ignored, [`area`](#area) and [`usable_area()`](#usable_area) are nil, [`wm.outputs:under`](./OutputList#under) skips it, and it comes last in `wm.outputs:all()`. Its name, modes and properties still read.
- Setting `mode`, `scale`, `position` or `transform` while ignored keeps the value for when it comes back, without firing `changed`.
- Setting it back to false puts the output where it was and fires [`added`](./OutputList#added).
- A tool such as `wlr-randr --output DP-1 --off` sets it too.

```lua
wm.outputs:name("HDMI-A-1").ignored = true
```

### `output.powered: boolean` {#powered}

False switches the monitor off. Unlike [`ignored`](#ignored), the output keeps its place: windows, panels and drawables stay where they are.

- Default: true. A reload keeps it.
- On a tty the monitor gets no signal and goes to standby. Nested, the window just stops being redrawn.
- Nothing is drawn for it, and windows that are only on it get no frame callbacks, so they stop drawing too.
- Setting it fires [`changed`](./OutputList#changed).
- Idle and power tools set it through the wlr output power protocol, `wlopm` for example.

```lua
for _, output in ipairs(wm.outputs:all()) do output.powered = false end
```

### `output.drawables: DrawableList` {#drawables}

Drawables on this output, placed against [`area()`](#area), not the usable area. `left = 0, right = 0, top = 0, bottom = 0` covers the whole output.

- A drawable's [`layer`](./Drawable#layer) puts it among the layer surfaces and windows.
- The list is dropped when the output goes.

```lua
local dimmer = DrawableRect({ left = 0, right = 0, top = 0, bottom = 0, color = "#00000060", layer = "overlay" })
output.drawables:add(dimmer)
output.drawables:remove(dimmer)
```

### `output.modes: OutputMode[]` <Badge type="info" text="read only" /> {#modes}

Every mode the output offers, in a new table each call.

- Under the nested backend there is one mode: the window's current size.

### `output.size: Size?` <Badge type="info" text="read only" /> {#size}

The size of the current mode, in physical pixels.

- nil when there is no mode.

### `output.area: Rect?` <Badge type="info" text="read only" /> {#area}

Where the output is in global coordinates. Starts at `position`; the size is the mode's size divided by the scale and turned by the transform.

- A 2560x1440 mode at scale 1.5 gives a 1707x960 area.

## Methods

### `output:usable_area() -> Rect?` {#usable_area}

[`area()`](#area) without the strips that panels reserve along its edges. Place windows inside it so panels don't cover them.

- A layer reserves its [`exclusive_zone`](./Layer#exclusive_zone) plus its margin on that edge.

```lua
local function maximize_on(target_window, target_output)
	local usable = target_output:usable_area()
	target_window.box.position = Animated.spring(usable.position)
	target_window:request_size(usable.size)
end
```

### `output:remove() -> nil` {#remove}

Removes a virtual output. [`removed`](./OutputList#removed) fires first, then its layers are closed and its drawables dropped.

- Does nothing on an output that is already gone.

**Errors** for an output that isn't virtual.

```lua
local preview = wm.outputs:name("preview")
if preview then preview:remove() end
```
