local arrange = {}

arrange.layouts = {
	dwindle = require("layouts.dwindle"),
	master = require("layouts.master"),
}
arrange.modes = { "dwindle", "master", "floating" }
arrange.settings = {
	default_mode = "dwindle",
	inner_gap = 8,
	outer_gap = 12,
	border = 2,
	titlebar = 26,
	corner_radius = 6,
	spring = { stiffness = 220, damping_ratio = 0.78 },
}
arrange.overlay_open = false

wm.store.arrange = wm.store.arrange or {}
local saved = wm.store.arrange
saved.outputs = saved.outputs or {}
saved.windows = saved.windows or {}

local GRAB_STRIP = 100

local live = {}
local focus_history = {}
local placed_listeners = {}
local mode_listeners = {}
local ready = false

local function key(window) return tostring(window.id) end
local function seat() return wm.input.seats:get(1) end

local function rect_at(position, size)
	return Rect(position.x, position.y, size.width, size.height)
end

local function offset_between(from, to)
	return Point(to.x - from.x, to.y - from.y)
end

local function index_of(list, value)
	for index, item in ipairs(list) do
		if item == value then return index end
	end
end

local function remove_value(list, value)
	local index = index_of(list, value)
	if index then table.remove(list, index) end
	return index
end

function arrange.entry(window)
	return saved.windows[key(window)]
end

function arrange.on_placed(listener) placed_listeners[#placed_listeners + 1] = listener end
function arrange.on_mode_changed(listener) mode_listeners[#mode_listeners + 1] = listener end

function arrange.output_state(output)
	local state = saved.outputs[output.name]
	if not state then
		state = { mode = arrange.settings.default_mode, order = {}, layouts = {} }
		saved.outputs[output.name] = state
	end
	for name, layout in pairs(arrange.layouts) do
		state.layouts[name] = state.layouts[name] or layout.new_state()
	end
	return state
end

function arrange.mode_of(output)
	return arrange.output_state(output).mode
end

function arrange.output_of(window)
	local entry = arrange.entry(window)
	return entry and entry.output and wm.outputs:name(entry.output)
end

function arrange.work_area(output)
	return output:usable_area():inset(arrange.settings.outer_gap)
end

local function frame_sides(style)
	local border = style == "fullscreen" and 0 or arrange.settings.border
	local title = style == "floating" and arrange.settings.titlebar or 0
	return border + title, border, border, border
end

function arrange.content_for_frame(frame, style)
	return frame:inset(frame_sides(style))
end

function arrange.frame_for_content(content, style)
	local top, right, bottom, left = frame_sides(style)
	return content:inset(-top, -right, -bottom, -left)
end

local snap_fractions = {
	maximized = { 0, 0, 1, 1 },
	left = { 0, 0, 0.5, 1 },
	right = { 0.5, 0, 0.5, 1 },
	top_left = { 0, 0, 0.5, 0.5 },
	top_right = { 0.5, 0, 0.5, 0.5 },
	bottom_left = { 0, 0.5, 0.5, 0.5 },
	bottom_right = { 0.5, 0.5, 0.5, 0.5 },
}
local snap_edges = {
	maximized = { tiled_left = true, tiled_right = true, tiled_top = true, tiled_bottom = true },
	left = { tiled_left = true, tiled_top = true, tiled_bottom = true },
	right = { tiled_right = true, tiled_top = true, tiled_bottom = true },
	top_left = { tiled_top = true, tiled_left = true },
	top_right = { tiled_top = true, tiled_right = true },
	bottom_left = { tiled_bottom = true, tiled_left = true },
	bottom_right = { tiled_bottom = true, tiled_right = true },
}

function arrange.snap_frame(output, zone)
	local area = output:usable_area()
	local fraction = snap_fractions[zone]
	local x = area.x + math.floor(area.width * fraction[1] + 0.5)
	local y = area.y + math.floor(area.height * fraction[2] + 0.5)
	local right = area.x + math.floor(area.width * (fraction[1] + fraction[3]) + 0.5)
	local bottom = area.y + math.floor(area.height * (fraction[2] + fraction[4]) + 0.5)
	return Rect(x, y, right - x, bottom - y)
end

function arrange.is_snap_zone(zone) return snap_fractions[zone] ~= nil end

local function set_states(window, style, entry)
	local snap = style == "floating" and entry.snap or nil
	local edges = snap and snap_edges[snap] or {}
	window.states:set("maximized", snap == "maximized")
	window.states:set("fullscreen", style == "fullscreen")
	for _, edge in ipairs({ "tiled_left", "tiled_right", "tiled_top", "tiled_bottom" }) do
		window.states:set(edge, style == "tiled" or edges[edge] == true)
	end
end

function arrange.move_window(window, content, animated)
	local position = Point(content.x, content.y)
	local size = { width = content.width, height = content.height }
	if animated == false then
		window.box.position = position
		window.box.size = size
	else
		window.box.position = Anim.spring(position, arrange.settings.spring)
		window.box.size = Anim.spring(size, arrange.settings.spring)
	end
	window:request_size(size)
end

local function place(window, style, content, animated)
	local entry = arrange.entry(window)
	arrange.move_window(window, content, animated)
	local radius = arrange.settings.corner_radius - arrange.settings.border
	if style == "floating" then
		window.box.corner_radius = { 0, 0, radius, radius }
	elseif style == "fullscreen" then
		window.box.corner_radius = 0
	else
		window.box.corner_radius = radius
	end
	set_states(window, style, entry)
	entry.style = style
	for _, listener in ipairs(placed_listeners) do listener(window, style, content) end
end

function arrange.is_floating(window)
	local entry = arrange.entry(window)
	if not entry or entry.fullscreen then return false end
	if entry.transient then return true end
	local output = arrange.output_of(window)
	return output ~= nil and arrange.mode_of(output) == "floating"
end

function arrange.ordered_windows(output)
	local result = {}
	for _, id in ipairs(arrange.output_state(output).order) do
		local window = live[id]
		local entry = saved.windows[id]
		if window and entry and not entry.minimized and not entry.fullscreen then
			result[#result + 1] = window
		end
	end
	return result
end

local function cascade(output, window)
	local area = arrange.work_area(output)
	local size = window.size
	local entry = arrange.entry(window)
	local width, height = size.width, size.height
	if entry.was_tiled then
		width = math.floor(area.width * 0.6)
		height = math.floor(area.height * 0.6)
	end
	width = math.min(width, area.width - 2 * arrange.settings.border)
	height = math.min(height, area.height - arrange.settings.titlebar - 2 * arrange.settings.border)
	local placed = 0
	for _, other in ipairs(arrange.ordered_windows(output)) do
		if other ~= window and arrange.entry(other).floating then placed = placed + 1 end
	end
	local step = placed % 6
	local x = area.x + 24 + step * 36
	local y = area.y + arrange.settings.titlebar + 24 + step * 32
	x = math.max(area.x, math.min(x, area.x + area.width - width))
	y = math.max(area.y + arrange.settings.titlebar, math.min(y, area.y + area.height - height))
	return Rect(x, y, width, height)
end

local function floating_content_area(output)
	return arrange.content_for_frame(output:usable_area(), "floating")
end

function arrange.fit_floating(rect, output)
	return floating_content_area(output):constrain(rect)
end

function arrange.reachable_floating(rect, output)
	local fitted = arrange.fit_floating(rect, output)
	local sized = Rect(rect.x, rect.y, fitted.width, fitted.height)
	local hidden = sized.width - math.min(GRAB_STRIP, sized.width)
	local above = arrange.settings.titlebar + arrange.settings.border
	return output:usable_area():inset(above, -hidden, -sized.height, -hidden):constrain(sized)
end

function arrange.floating_content(window, output)
	local entry = arrange.entry(window)
	if entry.snap then
		return arrange.content_for_frame(arrange.snap_frame(output, entry.snap), "floating")
	end
	if not entry.floating then
		if not window.size then return nil end
		entry.floating = cascade(output, window)
	end
	entry.floating = arrange.reachable_floating(entry.floating, output)
	return entry.floating
end

local function place_transient(window, animated)
	local entry = arrange.entry(window)
	if not entry.floating then
		local parent, size = window.parent, window.size
		if not size then return end
		local around = parent and parent.has_content and arrange.target_rect(parent)
			or arrange.work_area(arrange.output_of(window))
		entry.floating = rect_at(around:center() - Point(size.width / 2, size.height / 2), size)
	end
	entry.floating = arrange.fit_floating(entry.floating, arrange.output_of(window))
	place(window, "floating", entry.floating, animated)
end

function arrange.refresh(output, animated)
	if not ready or not output then return end
	local state = arrange.output_state(output)
	local windows = arrange.ordered_windows(output)
	if state.mode == "floating" then
		for _, window in ipairs(windows) do
			local content = arrange.floating_content(window, output)
			if content then place(window, "floating", content, animated) end
		end
	else
		local layout = arrange.layouts[state.mode]
		local rects = layout.arrange(arrange.work_area(output), #windows, state.layouts[state.mode], arrange.settings.inner_gap)
		for index, window in ipairs(windows) do
			place(window, "tiled", arrange.content_for_frame(rects[index], "tiled"), animated)
		end
	end
	for id, window in pairs(live) do
		local entry = saved.windows[id]
		if entry and entry.output == output.name and not entry.minimized then
			if entry.fullscreen then
				place(window, "fullscreen", output:area(), animated)
			elseif entry.transient then
				place_transient(window, animated)
			end
		end
	end
end

function arrange.refresh_all(animated)
	for _, output in ipairs(wm.outputs:all()) do arrange.refresh(output, animated) end
end

function arrange.set_mode(output, mode)
	if mode ~= "floating" and not arrange.layouts[mode] then error("no layout called " .. tostring(mode), 2) end
	local state = arrange.output_state(output)
	if state.mode == mode then return end
	if state.mode ~= "floating" then
		for _, window in ipairs(arrange.ordered_windows(output)) do arrange.entry(window).was_tiled = true end
	end
	state.mode = mode
	arrange.refresh(output)
	local focused = arrange.focused_window()
	if mode == "floating" and focused and arrange.output_of(focused) == output then focused:raise() end
	for _, listener in ipairs(mode_listeners) do listener(output, mode) end
end

function arrange.cycle_mode(output)
	output = output or arrange.focused_output()
	local index = index_of(arrange.modes, arrange.mode_of(output)) or 0
	arrange.set_mode(output, arrange.modes[index % #arrange.modes + 1])
	return arrange.mode_of(output)
end

function arrange.focused_window()
	local target = seat():focused()
	if target and target.kind == "window" then return target end
end

function arrange.focused_output()
	local window = arrange.focused_window()
	local output = window and arrange.output_of(window)
	if output then return output end
	local pointer = seat():pointer()
	local under = pointer and wm.outputs:under(pointer:position())[1]
	return under or wm.outputs:get(1)
end

function arrange.focus(window)
	if not window then
		seat():focus(nil)
		return
	end
	seat():focus(window)
	if arrange.is_floating(window) then window:raise() end
end

local function focus_fallback()
	for index = #focus_history, 1, -1 do
		local window = live[focus_history[index]]
		if window and window.box.visible then
			arrange.focus(window)
			return
		end
	end
	arrange.focus(nil)
end
arrange.focus_fallback = focus_fallback

function arrange.target_rect(window)
	local size = window.box.size and window.box.size:target() or window.size
	return size and rect_at(window.box.position:target(), size)
end

function arrange.drawn_rect(window)
	local size = window.box.size and window.box.size:now() or window.size
	return size and rect_at(window.box.position:now(), size)
end

local directions = { left = { -1, 0 }, right = { 1, 0 }, up = { 0, -1 }, down = { 0, 1 } }

function arrange.neighbor(window, direction)
	local from = arrange.target_rect(window)
	if not from then return nil end
	local dx, dy = directions[direction][1], directions[direction][2]
	local best, best_score
	for _, other in ipairs(wm.windows:all()) do
		local to = other ~= window and live[key(other)] and other.box.visible and arrange.target_rect(other)
		if to then
			local offset = to:center() - from:center()
			local x, y = offset.x, offset.y
			local along = x * dx + y * dy
			local across = math.abs(x * dy) + math.abs(y * dx)
			if along > 0 then
				local score = along + 2 * across
				if not best_score or score < best_score then best, best_score = other, score end
			end
		end
	end
	return best
end

function arrange.focus_direction(direction)
	local window = arrange.focused_window()
	local other = window and arrange.neighbor(window, direction)
	if other then arrange.focus(other) end
	return other
end

function arrange.swap_direction(direction)
	local window = arrange.focused_window()
	local other = window and arrange.neighbor(window, direction)
	if not other then return nil end
	local first, second = arrange.entry(window), arrange.entry(other)
	if first.transient or second.transient or first.fullscreen or second.fullscreen then return nil end
	local first_order = saved.outputs[first.output].order
	local second_order = saved.outputs[second.output].order
	local i, j = index_of(first_order, key(window)), index_of(second_order, key(other))
	if not i or not j then return nil end
	first_order[i], second_order[j] = key(other), key(window)
	first.output, second.output = second.output, first.output
	first.floating, second.floating = second.floating, first.floating
	first.snap, second.snap = second.snap, first.snap
	arrange.refresh(wm.outputs:name(first.output))
	if second.output ~= first.output then arrange.refresh(wm.outputs:name(second.output)) end
	return other
end

function arrange.resize_split(amount)
	local window = arrange.focused_window()
	local output = window and arrange.output_of(window)
	if not output then return end
	local state = arrange.output_state(output)
	local layout = arrange.layouts[state.mode]
	if not layout then return end
	local windows = arrange.ordered_windows(output)
	local index = index_of(windows, window)
	if not index then return end
	layout.resize(state.layouts[state.mode], index, #windows, amount)
	arrange.refresh(output)
end

function arrange.change_gaps(amount)
	local settings = arrange.settings
	settings.inner_gap = math.max(0, settings.inner_gap + amount)
	settings.outer_gap = math.max(0, settings.outer_gap + amount)
	arrange.refresh_all()
end

function arrange.move_to_output(window, output, position)
	local entry = arrange.entry(window)
	local from = arrange.output_of(window)
	if from ~= output then
		if from then
			remove_value(arrange.output_state(from).order, key(window))
			if entry.floating then entry.floating = entry.floating + offset_between(from:area(), output:area()) end
		end
		if not entry.transient then table.insert(arrange.output_state(output).order, key(window)) end
		entry.output = output.name
	end
	local size = entry.floating or window.size
	if position and size then
		entry.floating = rect_at(position, size)
		entry.snap = nil
	end
	if entry.floating then entry.floating = arrange.fit_floating(entry.floating, output) end
	if from and from ~= output then arrange.refresh(from) end
	arrange.refresh(output)
end

function arrange.set_floating(window, content, animated, fit_inside)
	local entry = arrange.entry(window)
	local output = arrange.output_of(window)
	entry.floating = Rect(content)
	if output and fit_inside then entry.floating = arrange.fit_floating(entry.floating, output) end
	if output and arrange.is_floating(window) then
		place(window, "floating", arrange.floating_content(window, output), animated)
	end
	return entry.floating
end

function arrange.follow_committed_size(window)
	local entry = arrange.entry(window)
	local size = window.size
	if not entry or not size or entry.style ~= "floating" or window.states:has("resizing") then return end
	window.box.size = Anim.spring({ width = size.width, height = size.height }, arrange.settings.spring)
end

function arrange.set_snap(window, zone, animated)
	local entry = arrange.entry(window)
	local output = arrange.output_of(window)
	if entry.snap and not zone and entry.floating and output then
		entry.floating = arrange.fit_floating(entry.floating, output)
	end
	entry.snap = zone
	if output and arrange.is_floating(window) then
		place(window, "floating", arrange.floating_content(window, output), animated)
	end
end

function arrange.set_minimized(window, minimized)
	local entry = arrange.entry(window)
	if not entry or entry.minimized == minimized then return end
	entry.minimized = minimized
	window.box.visible = not minimized
	arrange.refresh(arrange.output_of(window))
	if minimized then
		if arrange.focused_window() == window or not arrange.focused_window() then focus_fallback() end
	else
		arrange.focus(window)
	end
end

function arrange.minimized_windows()
	local result = {}
	for _, window in ipairs(wm.windows:all()) do
		local entry = live[key(window)] and arrange.entry(window)
		if entry and entry.minimized then result[#result + 1] = window end
	end
	return result
end

function arrange.set_fullscreen(window, fullscreen)
	local entry = arrange.entry(window)
	entry.fullscreen = fullscreen or nil
	arrange.refresh(arrange.output_of(window))
end

function arrange.windows()
	local result = {}
	for _, window in ipairs(wm.windows:all()) do
		if live[key(window)] then result[#result + 1] = window end
	end
	return result
end

local function initial_output()
	local focused = arrange.focused_window()
	local output = focused and arrange.output_of(focused)
	return output or arrange.focused_output()
end

local function adopt(window)
	local id = key(window)
	live[id] = window
	window.decoration = "server"
	local entry = saved.windows[id]
	if not entry then
		entry = {}
		saved.windows[id] = entry
		local output = initial_output()
		entry.output = output and output.name
		entry.transient = window.parent ~= nil or nil
		if output and not entry.transient then
			local order = arrange.output_state(output).order
			local focused = arrange.focused_window()
			local after = focused and index_of(order, key(focused))
			table.insert(order, after and after + 1 or #order + 1, id)
		end
	end
	if not entry.minimized then window.box.visible = true end

	window:on("first_content", function()
		arrange.refresh(arrange.output_of(window))
		arrange.focus(window)
	end)
	window:on("focus", function(_, _, focused)
		if not focused then return end
		remove_value(focus_history, id)
		focus_history[#focus_history + 1] = id
	end)
	window:on("closed", function()
		local output = arrange.output_of(window)
		if output then remove_value(arrange.output_state(output).order, id) end
		saved.windows[id] = nil
		live[id] = nil
		remove_value(focus_history, id)
		window.box.opacity = Anim.tween(0, 160)
		arrange.refresh(output)
		if not arrange.focused_window() then focus_fallback() end
	end)
	window:on("parent_changed", function()
		local current = arrange.entry(window)
		local transient = window.parent ~= nil or nil
		if not current or current.transient == transient then return end
		current.transient = transient
		local output = arrange.output_of(window)
		if output then
			local order = arrange.output_state(output).order
			if transient then
				remove_value(order, id)
			elseif not index_of(order, id) then
				order[#order + 1] = id
			end
		end
		arrange.refresh(output)
	end)
	window:on("resized", function() arrange.follow_committed_size(window) end)
	window:on("fullscreen_request", function() arrange.set_fullscreen(window, true) end)
	window:on("unfullscreen_request", function() arrange.set_fullscreen(window, false) end)

	if ready then
		arrange.refresh(arrange.output_of(window))
	end
end

wm.windows:on("new_window", adopt)

wm.outputs:on("added", function(output)
	local state = arrange.output_state(output)
	state.area = output:area()
	arrange.refresh(output)
end)

wm.outputs:on("changed", function(output)
	local state = arrange.output_state(output)
	local area = output:area()
	if state.area then
		local offset = offset_between(state.area, area)
		for id, entry in pairs(saved.windows) do
			if entry.output == output.name and live[id] and entry.floating then
				entry.floating = entry.floating + offset
			end
		end
	end
	state.area = area
	arrange.refresh(output)
end)

wm.outputs:on("removed", function(output)
	local target
	for _, other in ipairs(wm.outputs:all()) do
		if other ~= output then target = other break end
	end
	if not target then return end
	for id, entry in pairs(saved.windows) do
		local window = live[id]
		if window and entry.output == output.name then arrange.move_to_output(window, target) end
	end
	saved.outputs[output.name] = nil
end)

wm.layers:on("new_layer", function(layer)
	local function refresh() arrange.refresh(layer.output) end
	layer:on("first_content", refresh)
	layer:on("changed", refresh)
	layer:on("closed", refresh)
end)

wm:on("ready", function()
	ready = true
	for _, state in pairs(saved.outputs) do
		for index = #state.order, 1, -1 do
			if not live[state.order[index]] then table.remove(state.order, index) end
		end
	end
	for id in pairs(saved.windows) do
		if not live[id] then saved.windows[id] = nil end
	end
	arrange.refresh_all()
end)

return arrange
