# Outputs

Monitors are outputs. Each has a connector name such as `DP-1` or `eDP-1`, and a position in one shared coordinate space that windows are placed in.

To see the names of yours, run this in a terminal inside Hazel:

```sh
hazel eval 'local names = {} for name in pairs(wm.outputs) do names[#names + 1] = name end return names'
```

Nested, there is one output called `winit`.

All of these build on [your first config](../first-config).

## Monitor layout

Position, scale and mode per monitor, like Hyprland's `monitor=` lines.

```lua
local monitors = {
	["DP-1"] = { position = Point(0, 0), mode = { size = { width = 2560, height = 1440 }, refresh = 144000 } },
	["eDP-1"] = { position = Point(2560, 0), scale = 1.5 },
}

local function set_up_output(output)
	local wanted = monitors[output.name]
	if not wanted then return end
	if wanted.mode then output.mode = wanted.mode end
	if wanted.scale then output.scale = wanted.scale end
	if wanted.transform then output.transform = wanted.transform end
	if wanted.position then output.area = Rect(wanted.position, output.size) end
end

wm.outputs:on("added", set_up_output)
```

- `refresh` is in millihertz: 144000 is 144 Hz. Leave it out to get the highest rate at that size.
- Positions are in logical pixels, after scaling. A 2560x1440 monitor at scale 1.5 is 1707 wide, so the next one to its right starts at x 1707.
- Monitors aren't moved apart for you. Two that overlap show the same part of the desktop.
- `transform` turns a monitor: `"90"`, `"180"`, `"270"`, and `"flipped"` versions of each.
- `added` fires for monitors that are already there each time the config loads, and for each one plugged in later.

## From the command line

Tools that speak the wlr output management protocol change outputs from a terminal: `wlr-randr`, `kanshi`, and the display settings of shells such as DankMaterialShell.

```sh
wlr-randr --output eDP-1 --scale 1.5 --pos 2560,0
wlr-randr --output HDMI-A-1 --off
```

- Every change in one call is checked before any of it is used. A mode the monitor doesn't have fails the whole call.
- The changes go through the same fields the config sets, so `changed`, `added` and `removed` fire as usual.
- `--off` sets [`ignored`](/reference/Output#ignored) and `--on` clears it.
- `wlopm --off '*'` switches monitors off with [`powered`](/reference/Output#powered).

## Night light

wlsunset and gammastep tint the screen through the wlr gamma control protocol, and both work on a tty.

```lua
spawn("wlsunset", { "-l", "52.5", "-L", "13.4" })
```

- One program can tint an output at a time. A second one on the same output is told it failed, so run only one of them.
- The tint goes when the program exits, when the output is removed or [ignored](/reference/Output#ignored), and while you are on another VT. It comes back when you return.
- Nested Hazel and virtual outputs have no gamma. The program gets the same failure.

## Moving between outputs

`mod` + comma and period focus the window under the centre of the previous or next output. Add Shift to send the focused window there.

Works with [Tiling](./layouts#tiling): a tiled window joins the layout on the other output.

```lua
local function output_after(output, step)
	local outputs = wm.outputs:to_list()
	for index, each in ipairs(outputs) do
		if each == output then return outputs[(index - 1 + step) % #outputs + 1] end
	end
	return outputs[1]
end

local function current_output()
	local window = seat() and seat():focused("window")
	return window and output_of(window) or output_under_pointer()
end

for key, step in pairs({ comma = -1, period = 1 }) do
	bind(Modifiers(mod), key, function()
		local target = output_after(current_output(), step)
		local center = target.area():center()
		local pointer = seat() and seat().pointer
		if pointer then pointer.position = center end
		local window = wm.windows:under(center)
		if window then focus(window) end
	end)
	bind(Modifiers(mod, "shift"), key, function()
		local window = seat() and seat():focused("window")
		if not window then return end
		local source = output_of(window)
		local target = output_after(source, step)
		local from, to = source.area(), target.area()
		window.box.position = window.box.position() - from.position + to.position
		if wm.data.tiling then window.data.output_name = target.name end
		wm:emit("arrange")
	end)
end
```

## When a monitor is unplugged

Windows on an unplugged monitor would stay where it was, out of reach. This moves them to the first output left, once the monitor has been gone for its [`disconnect_delay`](/reference/Output#disconnect_delay).

```lua
wm.outputs:on("removed", function(removed)
	local fallback = wm.outputs:find(function(output) return output ~= removed and output.area ~= nil end)
	if not fallback then return end
	local from, to = removed.area(), fallback.area()
	for _, window in ipairs(wm.windows:to_list()) do
		if from:contains(window.box.position()) then
			window.box.position = window.box.position() - from.position + to.position
		end
	end
end)
```

[Tiling](./layouts#tiling) already moves tiled windows to an output that still exists. This recipe is for the floating ones.

## All of them

```lua
local monitors = {
	["DP-1"] = { position = Point(0, 0), mode = { size = { width = 2560, height = 1440 }, refresh = 144000 } },
	["eDP-1"] = { position = Point(2560, 0), scale = 1.5 },
}

local function set_up_output(output)
	local wanted = monitors[output.name]
	if not wanted then return end
	if wanted.mode then output.mode = wanted.mode end
	if wanted.scale then output.scale = wanted.scale end
	if wanted.transform then output.transform = wanted.transform end
	if wanted.position then output.area = Rect(wanted.position, output.size) end
end

wm.outputs:on("added", set_up_output)

local function output_after(output, step)
	local outputs = wm.outputs:to_list()
	for index, each in ipairs(outputs) do
		if each == output then return outputs[(index - 1 + step) % #outputs + 1] end
	end
	return outputs[1]
end

local function current_output()
	local window = seat() and seat():focused("window")
	return window and output_of(window) or output_under_pointer()
end

for key, step in pairs({ comma = -1, period = 1 }) do
	bind(Modifiers(mod), key, function()
		local target = output_after(current_output(), step)
		local center = target.area():center()
		local pointer = seat() and seat().pointer
		if pointer then pointer.position = center end
		local window = wm.windows:under(center)
		if window then focus(window) end
	end)
	bind(Modifiers(mod, "shift"), key, function()
		local window = seat() and seat():focused("window")
		if not window then return end
		local source = output_of(window)
		local target = output_after(source, step)
		local from, to = source.area(), target.area()
		window.box.position = window.box.position() - from.position + to.position
		if wm.data.tiling then window.data.output_name = target.name end
		wm:emit("arrange")
	end)
end

wm.outputs:on("removed", function(removed)
	local fallback = wm.outputs:find(function(output) return output ~= removed and output.area ~= nil end)
	if not fallback then return end
	local from, to = removed.area(), fallback.area()
	for _, window in ipairs(wm.windows:to_list()) do
		if from:contains(window.box.position()) then
			window.box.position = window.box.position() - from.position + to.position
		end
	end
end)
```
