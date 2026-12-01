local mod = "super"
local terminal = "foot"
local tile_windows = true
local keyboard_layout = "us"

local spawn_env = {}

local function spawn(program, args)
	local started, result = pcall(Process.spawn, program, args, { env = spawn_env })
	if not started then print(tostring(result):match("[^\n]*")) end
	return started and result or nil
end

local function seat()
	return wm.input.seats:get(1)
end

local function focused_window()
	local target = seat() and seat():focused()
	if target and target.kind == "window" then return target end
end

local function focus(window)
	if not seat() then return end
	seat():focus(window)
	if window then window.box:raise() end
end

local bindings = {}

local function bind(modifiers, key, action)
	local wanted = {}
	for name in modifiers:gmatch("%a+") do wanted[name] = true end
	bindings[#bindings + 1] = { modifiers = wanted, key = Key[key], action = action }
end

local function matches(binding, event)
	if event.raw_key ~= binding.key then return false end
	for _, name in ipairs({ "super", "shift", "ctrl", "alt" }) do
		if (binding.modifiers[name] or false) ~= event.modifiers[name] then return false end
	end
	return true
end

wm.input:on("key", function(event)
	if wm.is_session_locked or event.shortcuts_inhibited then return end
	for _, binding in ipairs(bindings) do
		if matches(binding, event) then
			event:prevent_default()
			if event.state == "Pressed" then binding.action() end
			return
		end
	end
end)

local function output_under_pointer()
	local pointer = seat() and seat():pointer()
	return pointer and wm.outputs:under(pointer:position())[1] or wm.outputs:get(1)
end

local function output_of(window)
	local size = window.size or { width = 0, height = 0 }
	local center = window.box.position:target() + Point(size.width / 2, size.height / 2)
	return wm.outputs:under(center)[1] or wm.outputs:get(1)
end

local function focus_topmost()
	local windows = wm.windows:all()
	for index = #windows, 1, -1 do
		local window = windows[index]
		if window.box.visible and window.has_content then return focus(window) end
	end
end

wm.windows:on("new_window", function(window)
	window:on("first_content", function(window)
		local area = output_under_pointer():usable_area()
		local size = window.size
		window.box.position = Point(
			math.floor(area.x + (area.width - size.width) / 2),
			math.floor(area.y + (area.height - size.height) / 2)
		)
		focus(window)
	end)
	window:on("closed", function()
		if not focused_window() then focus_topmost() end
	end)
end)

wm.input:on("pointer_button_forwarded", function(event)
	if event.state ~= "Pressed" then return end
	local clicked = event.pointer:window_under()
	if clicked then focus(clicked) end
end)

bind(mod, "Return", function() spawn(terminal) end)
bind(mod, "q", function()
	local window = focused_window()
	if window then window:close() end
end)
bind(mod .. " shift", "r", function() wm:reload() end)
bind(mod .. " shift", "e", function() wm:quit() end)

local function set_up_keyboard(keyboard)
	keyboard.layout = keyboard_layout
	keyboard.repeat_rate = 30
	keyboard.repeat_delay = 300
end

for _, each_seat in ipairs(wm.input.seats:all()) do
	local keyboard = each_seat:keyboard()
	if keyboard then set_up_keyboard(keyboard) end
end
wm.input:on("new_keyboard", set_up_keyboard)

local border_width = 2
local border_colors = { focused = "#88c0d0", unfocused = "#4c566a" }

wm.windows:on("new_window", function(window)
	window.decoration = "server"
	local border = Drawable.rect({
		left = -border_width, right = -border_width, top = -border_width, bottom = -border_width,
		border_width = border_width, border_color = border_colors.unfocused,
	})
	window.drawables:add(border)
	window:on("focus", function(_, _, window)
		local focused = #window.focused_seats > 0
		window.states:set("activated", focused)
		border.border_color = focused and border_colors.focused or border_colors.unfocused
	end)
	window:on("resized", function(window)
		border.visible = not window.states:has("fullscreen")
	end)
end)

local gap = 8
local float_app_ids = { ["org.pulseaudio.pavucontrol"] = true }
local spring = { stiffness = 300, damping_ratio = 0.85 }

wm.store.tiling = wm.store.tiling or { layout = "dwindle", order = {}, outputs = {}, floating = {} }
local tiling = wm.store.tiling

local layouts = {}

function layouts.dwindle(area, windows, gap)
	local rects, rest = {}, area
	for index = 1, #windows - 1 do
		local axis = rest.width >= rest.height and "horizontal" or "vertical"
		rects[index], rest = rest:split(axis, 0.5, gap)
	end
	rects[#windows] = rest
	return rects
end

local function is_tiled(window)
	local id = tostring(window.id)
	return window.has_content and window.box.visible and window.parent == nil
		and not window.states:has("fullscreen") and not window.states:has("maximized")
		and not tiling.floating[id] and not float_app_ids[window.app_id or ""]
end

local function tiled_output(window)
	local name = tiling.outputs[tostring(window.id)]
	return name and wm.outputs:name(name) or output_of(window)
end

local function tiled_windows(output)
	local by_id = {}
	for _, window in ipairs(wm.windows:all()) do by_id[tostring(window.id)] = window end
	local windows = {}
	for _, id in ipairs(tiling.order) do
		local window = by_id[id]
		if window and is_tiled(window) and tiled_output(window) == output then
			windows[#windows + 1] = window
		end
	end
	return windows
end

local offscreen = {}

local function place(window, rect, output)
	local x, y = math.floor(rect.x), math.floor(rect.y)
	local size = { width = math.floor(rect.x + rect.width) - x, height = math.floor(rect.y + rect.height) - y }
	window.box.position = Anim.spring(Point(x, y), spring)
	window.box.size = Anim.spring(size, spring)
	window:request_size(size)
	local outside = not output:area():contains(Point(x + size.width / 2, y + size.height / 2))
	if outside ~= (offscreen[window.id] or false) then
		offscreen[window.id] = outside
		window.box.opacity = Anim.tween(outside and 0 or 1, 150)
		window.box.input = not outside
	end
end

local function arrange()
	for _, output in ipairs(wm.outputs:all()) do
		local windows = tiled_windows(output)
		if #windows > 0 then
			local rects = layouts[tiling.layout](output:usable_area():inset(gap), windows, gap, output)
			for index, window in ipairs(windows) do place(window, rects[index], output) end
		end
	end
end

wm:on("arrange", arrange)
wm:on("ready", arrange)
wm.outputs:on("changed", arrange)
wm.outputs:on("removed", function() Timer.after(0, arrange) end)

wm.layers:on("new_layer", function(layer)
	layer:on("first_content", arrange)
	layer:on("changed", arrange)
	layer:on("closed", arrange)
end)

wm.windows:on("new_window", function(window)
	local id = tostring(window.id)
	window:on("first_content", function(window)
		if not tiling.outputs[id] then
			tiling.order[#tiling.order + 1] = id
			tiling.outputs[id] = output_of(window).name
			if not tile_windows then tiling.floating[id] = true end
		end
		arrange()
	end)
	window:on("closed", function(window)
		for index, other in ipairs(tiling.order) do
			if other == id then table.remove(tiling.order, index) break end
		end
		tiling.outputs[id], tiling.floating[id], offscreen[window.id] = nil, nil, nil
		arrange()
	end)
	window:on("resized", function(window)
		if is_tiled(window) then window.box.size = Anim.spring(window.size, spring) end
	end)
end)

bind(mod .. " shift", "space", function()
	local window = focused_window()
	if not window then return end
	local id = tostring(window.id)
	tiling.floating[id] = not tiling.floating[id] or nil
	if tiling.floating[id] then
		window.box.size = nil
		window.box:raise()
	end
	arrange()
end)

local function neighbour(window, step)
	local windows = tiled_windows(tiled_output(window))
	for index, other in ipairs(windows) do
		if other == window then return windows[(index - 1 + step) % #windows + 1] end
	end
end

local function swap_in_order(a, b)
	local first, second
	for index, id in ipairs(tiling.order) do
		if id == tostring(a.id) then first = index end
		if id == tostring(b.id) then second = index end
	end
	tiling.order[first], tiling.order[second] = tiling.order[second], tiling.order[first]
end

for key, step in pairs({ j = 1, k = -1 }) do
	bind(mod, key, function()
		local window = focused_window()
		local next_window = window and neighbour(window, step)
		if next_window then focus(next_window) end
	end)
	bind(mod .. " shift", key, function()
		local window = focused_window()
		local next_window = window and neighbour(window, step)
		if next_window and next_window ~= window then
			swap_in_order(window, next_window)
			wm:emit("arrange")
		end
	end)
end

wm.store.workspaces = wm.store.workspaces or { current = 1, of_window = {} }
local workspaces = wm.store.workspaces

local function show_workspace(number)
	workspaces.current = number
	for _, window in ipairs(wm.windows:all()) do
		local home = workspaces.of_window[tostring(window.id)] or 1
		window.box.visible = home == number
	end
	wm:emit("arrange")
	wm:emit("workspace_changed", number)
	if not focused_window() then focus_topmost() end
end

wm:on("show_workspace", show_workspace)

wm.windows:on("new_window", function(window)
	local id = tostring(window.id)
	workspaces.of_window[id] = workspaces.of_window[id] or workspaces.current
	window.box.visible = workspaces.of_window[id] == workspaces.current
	window:on("closed", function() workspaces.of_window[id] = nil end)
end)

for number = 1, 9 do
	bind(mod, tostring(number), function() show_workspace(number) end)
	bind(mod .. " shift", tostring(number), function()
		local window = focused_window()
		if not window or number == workspaces.current then return end
		workspaces.of_window[tostring(window.id)] = number
		window.box.visible = false
		wm:emit("arrange")
		focus_topmost()
	end)
end

local frames_before_filling = {}

local function fill(window, state, on)
	if window.states:has(state) == on then return end
	local id = tostring(window.id)
	if on and not (window.states:has("fullscreen") or window.states:has("maximized")) then
		frames_before_filling[id] = { position = window.box.position:target(), size = window.size }
	end
	local output = output_of(window)
	window.states:set(state, on)
	local area
	if window.states:has("fullscreen") then
		area = output:area()
	elseif window.states:has("maximized") then
		area = output:usable_area()
	end
	if area then
		window.box.size = nil
		window.box.position = Point(area.x, area.y)
		window:request_size({ width = area.width, height = area.height })
		window.box:raise()
	else
		local before = frames_before_filling[id]
		frames_before_filling[id] = nil
		if before then
			window.box.position = before.position
			window:request_size(before.size)
		end
	end
	wm:emit("arrange")
end

wm.windows:on("new_window", function(window)
	window:on("fullscreen_request", function(_, window) fill(window, "fullscreen", true) end)
	window:on("unfullscreen_request", function(window) fill(window, "fullscreen", false) end)
	window:on("maximize_request", function(window) fill(window, "maximized", true) end)
	window:on("unmaximize_request", function(window) fill(window, "maximized", false) end)
	window:on("closed", function() frames_before_filling[tostring(window.id)] = nil end)
end)

bind(mod, "f", function()
	local window = focused_window()
	if window then fill(window, "fullscreen", not window.states:has("fullscreen")) end
end)
bind(mod, "m", function()
	local window = focused_window()
	if window then fill(window, "maximized", not window.states:has("maximized")) end
end)

wm.windows:on("new_window", function(window)
	window:on("activation_request", function(token_age_ms, window)
		if token_age_ms == nil or token_age_ms < 3000 then focus(window) end
	end)
end)

local drag

local function start_drag(window, pointer, edges, from_app)
	drag = {
		window = window, pointer = pointer, edges = edges, from_app = from_app,
		start = pointer:position(), position = window.box.position:target(),
		size = window.size or { width = 0, height = 0 },
	}
	pointer:grab()
	window.box:raise()
end

local function drag_to(point)
	local moved = point - drag.start
	if not drag.edges then
		drag.window.box.position = drag.position + moved
		return
	end
	local x, y = drag.position.x, drag.position.y
	local width, height = drag.size.width, drag.size.height
	if drag.edges:find("right") then width = width + moved.x end
	if drag.edges:find("bottom") then height = height + moved.y end
	if drag.edges:find("left") then width, x = width - moved.x, x + moved.x end
	if drag.edges:find("top") then height, y = height - moved.y, y + moved.y end
	drag.window.box.position = Point(x, y)
	drag.window:request_size({ width = math.max(width, 100), height = math.max(height, 60) })
end

wm.input:on("pointer_button", function(event)
	if drag and event.state == "Released" then
		if not drag.from_app then event:prevent_default() end
		drag.pointer:ungrab()
		drag = nil
		return
	end
	if drag or event.state ~= "Pressed" or not event.modifiers[mod] then return end
	if event.button ~= Button.Left and event.button ~= Button.Right then return end
	local window = event.pointer:window_under()
	if not window then return end
	event:prevent_default()
	focus(window)
	start_drag(window, event.pointer, event.button == Button.Right and "bottom_right" or nil, false)
end)

wm.input:on("pointer_move", function(event)
	if drag then drag_to(event.position) end
end)

wm.windows:on("new_window", function(window)
	window:on("move_request", function(request, window)
		if not drag then start_drag(window, request.pointer, nil, true) end
	end)
	window:on("resize_request", function(request, window)
		local edges = request.edges == "none" and "bottom_right" or request.edges
		if not drag then start_drag(window, request.pointer, edges, true) end
	end)
end)
