local colors = {
	background = "#09090b",
	panel = "#18181b",
	control = "#27272a",
	picked = "#7c3aed",
	focus = "#a78bfa",
	text = "#fafafa",
	muted = "#a1a1aa",
	error = "#f87171",
}
local font_family = "Lexend"
local panel_width, padding, row_height, row_gap, control_width = 480, 32, 44, 16, 240

local choices = { mod = "super", windows = "tiling", keyboard = os.getenv("XKB_DEFAULT_LAYOUT") or "us" }
local options = {
	mod = { { label = "Super", value = "super" }, { label = "Alt", value = "alt" } },
	windows = { { label = "Tiling", value = "tiling" }, { label = "Floating", value = "floating" } },
}
local rows = {
	{ name = "mod", label = "Mod key" },
	{ name = "windows", label = "Windows" },
	{ name = "keyboard", label = "Keyboard" },
	{ name = "start" },
}
local focused_row = 1
local layout_loads = true
local write_error

local panels = {}

local terminals = { "foot", "kitty", "alacritty", "wezterm", "ghostty", "konsole", "gnome-terminal", "xterm" }

local function installed(program)
	for dir in (os.getenv("PATH") or ""):gmatch("[^:]+") do
		local file = io.open(dir .. "/" .. program, "r")
		if file then
			file:close()
			return true
		end
	end
	return false
end

local function first_installed_terminal()
	for _, terminal in ipairs(terminals) do
		if installed(terminal) then return terminal end
	end
	return terminals[1]
end

local function set_layout(device)
	if not device.capabilities:has("keyboard") then return end
	layout_loads = layout_loads and choices.keyboard ~= "" and pcall(function() device.keyboard_layout = choices.keyboard end)
end

local function apply_layout()
	layout_loads = choices.keyboard ~= ""
	for _, device in ipairs(wm.input.devices:to_list()) do set_layout(device) end
end

local function text(spec)
	spec.font = spec.font or { family = font_family, size = 15 }
	spec.color = spec.color or colors.text
	return DrawableText(spec)
end

local function vertically_centered_top(top, height, size)
	local metrics = DrawableText.measure("Hg", { family = font_family, size = size })
	return top + math.floor((height - metrics.height) / 2)
end

local function build_segments(output, row, left, top)
	local container = DrawableRect({
		left = left, top = top, width = control_width, height = row_height,
		radius = 10, color = colors.control, border_width = 2, border_color = colors.control,
	})
	output.drawables:add(container)
	local segments = {}
	local segment_width = (control_width - 8) / #options[row.name]
	for index, option in ipairs(options[row.name]) do
		local segment_left = left + 4 + (index - 1) * segment_width
		local background = DrawableRect({
			left = segment_left, top = top + 4, width = segment_width, height = row_height - 8, radius = 7,
		})
		local label = text({
			left = segment_left, top = vertically_centered_top(top, row_height, 15),
			width = segment_width, align = Point(0.5, 0), text = option.label,
		})
		output.drawables:add(background)
		output.drawables:add(label)
		segments[index] = { background = background, value = option.value }
	end
	return { container = container, segments = segments }
end

local function build_field(output, left, top)
	local field = DrawableRect({
		left = left, top = top, width = control_width, height = row_height,
		radius = 10, color = colors.control, border_width = 2, border_color = colors.control,
	})
	local value = text({ left = left + 14, top = vertically_centered_top(top, row_height, 15), text = choices.keyboard })
	local caret = DrawableRect({ left = left + 14, top = top + 12, width = 2, height = row_height - 24, color = colors.focus })
	output.drawables:add(field)
	output.drawables:add(value)
	output.drawables:add(caret)
	return { container = field, value = value, caret = caret, left = left + 14 }
end

local function build_panel(output)
	local screen = output.size
	local inner_width = panel_width - 2 * padding
	local panel_height = padding + 56 + #rows * (row_height + row_gap) - row_gap + 4 + padding
	local panel_left = math.floor((screen.width - panel_width) / 2)
	local panel_top = math.floor((screen.height - panel_height) / 2)

	output.drawables:add(DrawableRect({ left = 0, right = 0, top = 0, bottom = 0, layer = "background", color = colors.background }))
	output.drawables:add(DrawableRect({
		left = panel_left, top = panel_top, width = panel_width, height = panel_height, radius = 16, color = colors.panel,
	}))
	output.drawables:add(text({
		left = panel_left + padding, top = panel_top + padding, text = "Hazel",
		font = { family = font_family, size = 32, weight = 600 },
	}))

	local panel = { output = output }
	local control_left = panel_left + panel_width - padding - control_width
	for index, row in ipairs(rows) do
		local top = panel_top + padding + 56 + (index - 1) * (row_height + row_gap)
		if row.label then
			output.drawables:add(text({
				left = panel_left + padding, top = vertically_centered_top(top, row_height, 15),
				text = row.label, color = colors.muted,
			}))
		end
		if options[row.name] then
			panel[row.name] = build_segments(output, row, control_left, top)
		elseif row.name == "keyboard" then
			panel.keyboard = build_field(output, control_left, top)
		else
			panel.start = {
				container = DrawableRect({
					left = panel_left + padding, top = top, width = inner_width, height = row_height + 4,
					radius = 10, color = colors.picked, border_width = 2, border_color = colors.picked,
				}),
			}
			output.drawables:add(panel.start.container)
			output.drawables:add(text({
				left = panel_left + padding, top = vertically_centered_top(top, row_height + 4, 16), width = inner_width,
				align = Point(0.5, 0), text = "Start", font = { family = font_family, size = 16, weight = 600 },
			}))
			panel.error = text({
				left = panel_left + padding, top = top + row_height + 4 + padding + 12, width = inner_width,
				align = Point(0.5, 0), wrap = true, text = "", color = colors.error, font = { family = font_family, size = 13 },
			})
			output.drawables:add(panel.error)
		end
	end
	return panel
end

local function redraw()
	for _, panel in pairs(panels) do
		for index, row in ipairs(rows) do
			local control = panel[row.name]
			local focused = index == focused_row
			local border = focused and colors.focus or (row.name == "start" and colors.picked or colors.control)
			if row.name == "keyboard" and not layout_loads then border = colors.error end
			control.container.border_color = Animated.tween(border, 120)
			for _, segment in ipairs(control.segments or {}) do
				segment.background.color = Animated.tween(segment.value == choices[row.name] and colors.picked or colors.control, 120)
			end
		end
		local field = panel.keyboard
		field.value.text = choices.keyboard
		field.caret.left = field.left + DrawableText.measure(choices.keyboard, { family = font_family, size = 15 }).width + 1
		field.caret.visible = rows[focused_row].name == "keyboard"
		panel.error.text = write_error or ""
	end
end

local function filled_starter(starter)
	local values = {
		mod = string.format("%q", choices.mod),
		tile_windows = tostring(choices.windows == "tiling"),
		keyboard_layout = string.format("%q", choices.keyboard),
		terminal = string.format("%q", first_installed_terminal()),
	}
	local filled = "\n" .. starter
	for name, value in pairs(values) do
		local replaced
		filled, replaced = filled:gsub("\nlocal " .. name .. " = [^\n]*", function() return "\nlocal " .. name .. " = " .. value end, 1)
		if replaced ~= 1 then error("starter.lua has no line for " .. name) end
	end
	return filled:sub(2)
end

local function exists(path)
	local file = io.open(path, "r")
	if file then file:close() end
	return file ~= nil
end

local function write_file(path, contents)
	local file = assert(io.open(path, "w"))
	file:write(contents)
	file:close()
end

local function write_luarc()
	local path = wm.config_dir .. "/.luarc.json"
	if exists(path) then return end
	local data_home = os.getenv("XDG_DATA_HOME")
	local typedefs_dir = data_home and data_home:match("^/") and data_home .. "/hazel" or "~/.local/share/hazel"
	write_file(path, string.format('{\n\t"workspace.library": [%q]\n}\n', typedefs_dir))
end

local function write_config()
	local path = wm.config_dir .. "/main.lua"
	if exists(path) then return end
	local starter_file = assert(io.open(wm.compositor_dir .. "/starter.lua", "r"))
	local starter = starter_file:read("a")
	starter_file:close()
	write_file(path, filled_starter(starter))
	local written, message = pcall(write_luarc)
	if not written then print(message) end
end

local function start()
	if not layout_loads then
		focused_row = 3
		return redraw()
	end
	Process.spawn("mkdir", { "-p", wm.config_dir }, {
		on_exit = function(report)
			local written, message = report.status == 0, "Can't create " .. wm.config_dir
			if written then written, message = pcall(write_config) end
			if written then return wm:reload() end
			write_error = tostring(message):match("[^\n]*")
			print(write_error)
			redraw()
		end,
	})
end

local function pick(row_name, step)
	local list = options[row_name]
	for index, option in ipairs(list) do
		if option.value == choices[row_name] then
			choices[row_name] = list[(index - 1 + step) % #list + 1].value
			return
		end
	end
end

local function edit_layout(event)
	local name = tostring(event.key)
	if name == "BackSpace" then
		choices.keyboard = choices.keyboard:sub(1, -2)
	elseif name:match("^%a$") then
		choices.keyboard = choices.keyboard .. name:lower()
	elseif name == "comma" then
		choices.keyboard = choices.keyboard .. ","
	else
		return
	end
	apply_layout()
end

wm.input:on("key", function(event)
	event:prevent_default()
	if not event.pressed then return end
	local name = tostring(event.raw_key)
	local row = rows[focused_row].name
	if name == "Return" or name == "KP_Enter" then
		return start()
	elseif name == "Tab" then
		focused_row = (focused_row - 1 + (event.modifiers.shift and -1 or 1)) % #rows + 1
	elseif name == "Down" then
		focused_row = math.min(focused_row + 1, #rows)
	elseif name == "Up" then
		focused_row = math.max(focused_row - 1, 1)
	elseif options[row] and (name == "Left" or name == "Right") then
		pick(row, name == "Left" and -1 or 1)
	elseif row == "keyboard" then
		edit_layout(event)
	end
	redraw()
end)

wm.input:on("pointer_button", function(event)
	event:prevent_default()
	if event.button ~= Button.Left or not event.pressed then return end
	local point = event.pointer.position:now()
	for _, panel in pairs(panels) do
		for index, row in ipairs(rows) do
			local control = panel[row.name]
			for _, segment in ipairs(control.segments or {}) do
				if segment.background:contains(point) then
					choices[row.name] = segment.value
					focused_row = index
				end
			end
			if control.container:contains(point) then
				focused_row = index
				if row.name == "start" then return start() end
			end
		end
	end
	redraw()
end)

wm.input:on("new_device", function(device)
	set_layout(device)
	redraw()
end)

wm.outputs:on("added", function(output)
	panels[output.name] = build_panel(output)
	redraw()
end)
wm.outputs:on("removed", function(output) panels[output.name] = nil end)

