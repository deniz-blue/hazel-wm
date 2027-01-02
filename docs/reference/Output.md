# Class `Output` <Badge type="tip" text="storable in data" />

A monitor, nested Hazel's window, or a virtual output, from [`wm.outputs`](./OutputList).

Implements: <ReferenceIcon page="DataOwner" /> [`DataOwner`](./DataOwner).

Once the output is gone:

- every property reads nil, and `usable_area()` returns nil
- `modes()` returns an empty table
- setting `mode`, `transform`, `area`, `scale`, `ignored`, `powered` or `disconnect_delay` does nothing
- assigning or adding to `drawables` raises an error

## Properties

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

**Errors** on a tty when the monitor has no mode of that size and refresh, and for any mode but its own on a virtual output. Under the nested backend, for a size outside 1x1 to 16384x16384.

```lua
local function use_highest_refresh(target)
	local best
	for _, mode in ipairs(target.modes) do
		if mode.size.width == target.mode.size.width and mode.size.height == target.mode.size.height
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

- `"90"`, `"270"`, `"flipped_90"` and `"flipped_270"` swap the width and height of [`size`](#size).
- It puts [`area`](#area) back to the new `size`, at the same corner.

**Errors** for any other name. The message lists the valid ones.

### `output.area: Rect | Animated` {#area}

The part of the global layout, the coordinates windows are placed in, that the output shows. Assigning it moves or zooms the output and fires `changed`. Reads back as an [Animated](./Animated): call it for the rect, or `:now()` for the one on screen.

- It starts as the output's top-left corner with its [`size`](#size). With another size, the screen shows that rect scaled to fill it. The zoom is `size.width / area.width`, so an area twice as wide as `size` shows everything at half size.
- Zoomed with the area: windows, desktop and window drawables, and everything that finds the place in the layout behind a point on the screen, such as clicks, absolute pointers and [`wm.outputs:under`](./OutputList#under). Windows the area brings into view get frame callbacks.
- Relative pointer motion is divided by the zoom, so the pointer crosses the screen at the same speed.
- Not zoomed: panels and other layer surfaces, the lock screen, output drawables, cursor drawables and the cursor image. Apps keep the same size and [`scale`](#scale), and [`usable_area()`](#usable_area) is always at `size`.
- With an Animated, the output slides or zooms: each frame it shows the animated rect. A plain Rect moves it at once.
- Calling it and `changed` have the new rect as soon as it is assigned, not each frame.
- The corner is rounded to whole units.
- Outputs aren't moved apart for you. Two that overlap show the same part of the layout.
- Pointers keep their position in the layout when an area moves. Assign [`pointer.position`](./Pointer#position) if you want them to follow.
- A change of [`mode`](#mode), [`scale`](#scale) or [`transform`](#transform) puts it back to the new `size`, at the same corner.
- A reload keeps a running animation. Moving the output from outside, with `wlr-randr` for example, stops it and keeps the area's size.

**Errors** for a rect whose aspect ratio isn't that of `size`.

```lua
local output = wm.outputs[1]
local cell = output.area()
output.area = Animated.spring(cell + Point(cell.width, 0))
```

Zoom out to half size around the middle:

```lua
local shown = output.area()
local wider = output.size * 2
output.area = Animated.spring(Rect(shown:center() - Point(wider.width / 2, wider.height / 2), wider))
```

```lua
local function place_side_by_side()
	local x = 0
	for _, placed in ipairs(wm.outputs:to_list()) do
		placed.area = Rect(Point(x, 0), placed.size)
		x = x + placed.size.width
	end
end
place_side_by_side()
```

### `output.scale: number` {#scale}

How many physical pixels make one logical pixel. Fractions such as 1.25 or 1.5 work.

- Assigning it changes [`size`](#size), puts [`area`](#area) back to that size at the same corner, and fires `changed`. Apps on the output are told the new scale.

**Errors** outside 0.25 to 8.

### `output.ignored: boolean` <Badge type="tip" text="kept on reload" /> {#ignored}

True takes the output out of the layout, as if it were unplugged, while it stays in [`wm.outputs`](./OutputList).

- Default: false.
- Setting it to true fires [`removed`](./OutputList#removed) first, so the same handler that moves windows off an unplugged monitor moves them off this one. Then its layers are closed, its drawables dropped, apps lose its `wl_output`, and the monitor is switched off.
- While ignored, [`area`](#area) and [`usable_area()`](#usable_area) are nil, [`wm.outputs:under`](./OutputList#under) skips it, and it comes last in `wm.outputs:to_list()`. Its name, modes and properties still read.
- Setting `mode`, `scale`, `area` or `transform` while ignored keeps the value for when it comes back, without firing `changed`.
- Setting it back to false puts the output where it was and fires [`added`](./OutputList#added).
- A tool such as `wlr-randr --output DP-1 --off` sets it too.

```lua
wm.outputs:name("HDMI-A-1").ignored = true
```

### `output.powered: boolean` <Badge type="tip" text="kept on reload" /> {#powered}

False switches the monitor off. Unlike [`ignored`](#ignored), the output keeps its place: windows, panels and drawables stay where they are.

- Default: true.
- On a tty the monitor gets no signal and goes to standby. Nested, the window just stops being redrawn.
- Nothing is drawn for it, and windows that are only on it get no frame callbacks, so they stop drawing too.
- Setting it fires [`changed`](./OutputList#changed).
- Idle and power tools set it through the wlr output power protocol, `wlopm` for example.

```lua
for _, output in ipairs(wm.outputs:to_list()) do output.powered = false end
```

### `output.disconnect_delay: number` <Badge type="tip" text="kept on reload" /> {#disconnect_delay}

How many milliseconds the output stays after its monitor disappears. Some monitors drop off for a moment when they sleep, wake or switch input.

- Default: 1000. 0 removes the output as soon as the monitor goes.
- If Hazel is still checking the connectors when the time runs out, it waits for the answer before removing the output.
- While it waits, the output keeps its windows, panels, drawables and `data`. Nothing is drawn for it, windows that are only on it get no frame callbacks, and captures of it fail.
- The same monitor coming back on the same connector in time fires neither [`removed`](./OutputList#removed) nor [`added`](./OutputList#added). It keeps its mode if the monitor still offers it, and `changed` fires if not.
- A monitor counts as the same when its EDID matches. A different one, or one without an EDID, removes the old output at once and is added as a new one.
- Assigning it while the output waits counts from when the monitor went.
- A virtual output has no monitor and is removed at once.

```lua
wm.outputs:on("added", function(added) added.disconnect_delay = 3000 end)
```

### `output.drawables: DrawableList` {#drawables}

Drawables on this output, placed against the screen at [`size`](#size), not the usable area. `left = 0, right = 0, top = 0, bottom = 0` covers the whole output, however [`area`](#area) is zoomed.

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

The size of the screen in logical pixels: the mode's size turned by the transform and divided by the scale, rounded up. [`mode.size`](./OutputMode#size) has the physical pixels.

- A 2560x1440 mode at scale 1.5 gives 1707x960.
- Panels, fullscreen windows and anything else that fills the screen use this, whatever [`area`](#area) shows.
- nil when there is no mode.

## Methods

### `output:usable_area() -> Rect?` {#usable_area}

The corner of [`area`](#area)'s target with the output's [`size`](#size), without the strips that panels reserve along its edges. Place windows inside it so panels don't cover them. It is never zoomed.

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
