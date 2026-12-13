# Drawing

Hazel draws rectangles, text, PNG images and window pictures for the config. They are called [drawables](/reference/Drawable), and each one is placed against a window, an output, the cursor or the desktop, much like CSS absolute positioning: `left`, `right`, `top`, `bottom`, `width` and `height`, with negative values reaching outside.

All of these build on [your first config](../first-config).

## Title bars

A bar above each window with its title, darker when the window isn't focused.

```lua
local title_bar_height = 26
local title_bar_colors = { focused = "#5e81ac", unfocused = "#3b4252", text = "#eceff4" }

local function new_title_bar(window)
	local bar = DrawableRect({
		left = 0, right = 0, top = -title_bar_height, height = title_bar_height + 8,
		z = -1, radius = 8, color = title_bar_colors.unfocused,
	})
	local title = DrawableText({
		left = 10, right = 10, top = -title_bar_height + 5,
		text = window.title or "", font = { size = 13, weight = 600 }, color = title_bar_colors.text,
	})
	window.drawables = { bar, title }
	return { bar = bar, title = title }
end

wm.windows:on("new_window", function(window)
	window.decoration = "server"
	window.data.title_bar = window.data.title_bar or new_title_bar(window)
	local bar, title = window.data.title_bar.bar, window.data.title_bar.title
	window:on("title_changed", function(window) title.text = window.title or "" end)
	window:on("resized", function(window)
		bar.visible = not window.states:has("fullscreen")
		title.visible = bar.visible
	end)
	window:on("focus", function(_, _, window)
		local focused = #window.focused_seats > 0
		bar.color = Animated.tween(focused and title_bar_colors.focused or title_bar_colors.unfocused, 150)
	end)
end)
```

- The bar is kept in [`window.data`](/reference/Drawable#reloading), so it stays on screen through a reload. It also keeps its looks: after changing a colour or size here, restart Hazel to see it on windows that are already open.
- The bar reaches 8 pixels down behind the window (`z = -1` is behind it), so its rounded bottom corners are hidden.
- `left` and `right` give the title a box 20 pixels narrower than the window, and a longer title is cut with "…".
- With [Tiling](./layouts#tiling), raise `gap` to at least `title_bar_height` plus a few pixels, or the bar covers the window above it.

## A wallpaper

A PNG stretched over every output, behind everything. Relative paths are looked up in the config directory.

```lua
local wallpaper = "wallpaper.png"

wm.outputs:on("added", function(output)
	output.drawables:add(DrawableImage({
		path = wallpaper, left = 0, right = 0, top = 0, bottom = 0, layer = "background",
	}))
end)
```

`DrawableImage` reads PNG files only. For other formats, or to keep the picture's aspect ratio, start `swaybg` from [Session](./session#autostart) instead. For a plain colour, set [`wm.backdrop_color`](../../reference/Wm#backdrop_color), which shows wherever nothing is drawn.

## A clock

The time in the top-right corner of every output. The timer checks it every second, so the minute turns over on time.

```lua
local function new_clock()
	return DrawableText({
		right = 16, width = 200, top = 10, align = Point(1, 0),
		text = os.date("%H:%M"), font = { family = "monospace", size = 15 }, color = "#eceff4",
	})
end

wm.outputs:on("added", function(output)
	output.data.clock = output.data.clock or new_clock()
	output.drawables:remove(output.data.clock)
	output.drawables:add(output.data.clock)
end)

Timer.every(1000, function()
	local now = os.date("%H:%M")
	for _, output in ipairs(wm.outputs:to_list()) do
		if output.data.clock then output.data.clock.text = now end
	end
end)
```

The clock is kept in [`output.data`](/reference/DataOwner#data), so it stays on screen through a reload. As with the title bars, a changed font or colour shows after a restart. An [ignored](/reference/Output#ignored) output keeps its data but drops its drawables, so `added` puts the clock back each time. The `remove` first is for after a reload, when it is still there.

Drawables on an output sit in front of windows by default (`layer = "top"`), the same depth as most bars. A bar at the top of the screen, such as waybar from [Panels and lock screens](./panels-and-lock), covers the clock. Use `bottom = 10` instead of `top = 10` then, or leave the clock out.

## A workspace indicator

A row of dots at the bottom of every output, the current workspace lit.

Needs [Workspaces](./layouts#workspaces).

```lua
local dot_size, dot_gap = 8, 6

local function new_dots()
	local dots = {}
	for number = 1, 9 do
		dots[number] = DrawableRect({ bottom = 12, width = dot_size, height = dot_size, radius = dot_size / 2 })
	end
	return dots
end

local function light_dots(current)
	for _, output in ipairs(wm.outputs:to_list()) do
		for number, dot in ipairs(output.data.workspace_dots or {}) do
			dot.color = Animated.tween(number == current and "#eceff4" or "#eceff440", 150)
		end
	end
end

wm.outputs:on("added", function(output)
	output.data.workspace_dots = output.data.workspace_dots or new_dots()
	local row_width = 9 * dot_size + 8 * dot_gap
	local screen = output.size
	for number, dot in ipairs(output.data.workspace_dots) do
		dot.left = (screen.width - row_width) / 2 + (number - 1) * (dot_size + dot_gap)
		output.drawables:remove(dot)
		output.drawables:add(dot)
	end
	light_dots(wm.data.workspaces and wm.data.workspaces.current or 1)
end)

wm:on("workspace_changed", light_dots)
```

The dots are kept in `output.data` like the clock. They are centred when the output is added, so after changing an output's scale or mode, the next reload centres them again.

## A clickable menu

A column of rows at the top left of every output. Each row lights up under the pointer, and a click on it logs its name. The background and the rows are children of one container, so the rows stack by themselves and the background follows their size.

```lua
local function new_menu(names)
	local background = DrawableRect({ inset = Insets(0), z = -1, radius = 8, color = "#2e3440" })
	local menu = DrawableContainer({
		left = 16, top = 16, width = 160,
		flow = "column", gap = 2, padding = Insets(6),
		drawables = { background },
	})
	for _, name in ipairs(names) do
		local row = DrawableText({ text = name, height = 24, color = "#eceff4", font = { size = 14 } })
		row:on("pointer_enter", function() row.color = Animated.tween("#88c0d0", 100) end)
		row:on("pointer_leave", function() row.color = Animated.tween("#eceff4", 100) end)
		row:on("pointer_button", function(event)
			if event.pressed and event.button == Button.Left then
				event:prevent_default()
				print("picked " .. name)
			end
		end)
		menu.drawables:add(row)
	end
	return menu
end

wm.outputs:on("added", function(output)
	output.drawables:add(new_menu({ "terminal", "browser", "files" }))
end)
```

`prevent_default` keeps the click from the window under the menu. Setting `child_spring = {}` on the container makes rows added or removed later grow in and shrink out. See [DrawableContainer](/reference/DrawableContainer).

## All of them

```lua
local title_bar_height = 26
local title_bar_colors = { focused = "#5e81ac", unfocused = "#3b4252", text = "#eceff4" }

local function new_title_bar(window)
	local bar = DrawableRect({
		left = 0, right = 0, top = -title_bar_height, height = title_bar_height + 8,
		z = -1, radius = 8, color = title_bar_colors.unfocused,
	})
	local title = DrawableText({
		left = 10, right = 10, top = -title_bar_height + 5,
		text = window.title or "", font = { size = 13, weight = 600 }, color = title_bar_colors.text,
	})
	window.drawables = { bar, title }
	return { bar = bar, title = title }
end

wm.windows:on("new_window", function(window)
	window.decoration = "server"
	window.data.title_bar = window.data.title_bar or new_title_bar(window)
	local bar, title = window.data.title_bar.bar, window.data.title_bar.title
	window:on("title_changed", function(window) title.text = window.title or "" end)
	window:on("resized", function(window)
		bar.visible = not window.states:has("fullscreen")
		title.visible = bar.visible
	end)
	window:on("focus", function(_, _, window)
		local focused = #window.focused_seats > 0
		bar.color = Animated.tween(focused and title_bar_colors.focused or title_bar_colors.unfocused, 150)
	end)
end)

local wallpaper = "wallpaper.png"

wm.outputs:on("added", function(output)
	output.drawables:add(DrawableImage({
		path = wallpaper, left = 0, right = 0, top = 0, bottom = 0, layer = "background",
	}))
end)

local function new_clock()
	return DrawableText({
		right = 16, width = 200, top = 10, align = Point(1, 0),
		text = os.date("%H:%M"), font = { family = "monospace", size = 15 }, color = "#eceff4",
	})
end

wm.outputs:on("added", function(output)
	output.data.clock = output.data.clock or new_clock()
	output.drawables:remove(output.data.clock)
	output.drawables:add(output.data.clock)
end)

Timer.every(1000, function()
	local now = os.date("%H:%M")
	for _, output in ipairs(wm.outputs:to_list()) do
		if output.data.clock then output.data.clock.text = now end
	end
end)

local dot_size, dot_gap = 8, 6

local function new_dots()
	local dots = {}
	for number = 1, 9 do
		dots[number] = DrawableRect({ bottom = 12, width = dot_size, height = dot_size, radius = dot_size / 2 })
	end
	return dots
end

local function light_dots(current)
	for _, output in ipairs(wm.outputs:to_list()) do
		for number, dot in ipairs(output.data.workspace_dots or {}) do
			dot.color = Animated.tween(number == current and "#eceff4" or "#eceff440", 150)
		end
	end
end

wm.outputs:on("added", function(output)
	output.data.workspace_dots = output.data.workspace_dots or new_dots()
	local row_width = 9 * dot_size + 8 * dot_gap
	local screen = output.size
	for number, dot in ipairs(output.data.workspace_dots) do
		dot.left = (screen.width - row_width) / 2 + (number - 1) * (dot_size + dot_gap)
		output.drawables:remove(dot)
		output.drawables:add(dot)
	end
	light_dots(wm.data.workspaces and wm.data.workspaces.current or 1)
end)

wm:on("workspace_changed", light_dots)
```
