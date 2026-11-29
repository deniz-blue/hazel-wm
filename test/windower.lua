local arrange = require("arrange")

local windower = {}

local settings = arrange.settings
windower.colors = {
	frame = "#3b4252ff",
	frame_focused = "#5e81acff",
	title = "#eceff4ff",
	hidden = "#eceff400",
	snap_fill = "#88c0d033",
	snap_border = "#88c0d0cc",
	buttons = {
		close = { "#bf616aff", "#e0848cff" },
		maximize = { "#a3be8cff", "#c4dcaeff" },
		minimize = { "#ebcb8bff", "#f5deb0ff" },
	},
}
local colors = windower.colors
local BUTTON, BUTTON_GAP, BUTTON_MARGIN = 14, 8, 10
local BUTTON_ORDER = { "close", "maximize", "minimize" }
local RESIZE_REACH, CORNER_REACH = 6, 16
local SNAP_EDGE, SNAP_CORNER = 4, 80
local MINIMUM_WIDTH, MINIMUM_HEIGHT = 120, 60
local DOUBLE_CLICK_MS = 400
local DRAG_THRESHOLD = 4

local decorations = {}
local drag
local pressed_button
local hovered
local last_titlebar_click

local function key(window) return tostring(window.id) end

local function title_of(window)
	return window.title or window.app_id or ""
end

local function frame_top(style)
	if style == "floating" then return -(settings.titlebar + settings.border) end
	if style == "fullscreen" then return 0 end
	return -settings.border
end

local function button_top()
	return -settings.titlebar + math.floor((settings.titlebar - BUTTON) / 2)
end

local function button_right(index)
	return BUTTON_MARGIN + (index - 1) * (BUTTON + BUTTON_GAP)
end

local function decoration(window)
	local id = key(window)
	if decorations[id] then return decorations[id] end
	local entry = arrange.entry(window)
	local style = entry and entry.style or "tiled"
	local floating = style == "floating"
	local border = style == "fullscreen" and 0 or settings.border
	local focused = arrange.focused_window() == window
	local made = {
		style = style,
		frame = Drawable.rect({
			left = -border, right = -border, top = frame_top(style), bottom = -border,
			z = -1, radius = settings.corner_radius,
			fill = focused and colors.frame_focused or colors.frame,
			visible = style ~= "fullscreen",
		}),
		title = Drawable.text({
			left = 10, top = -settings.titlebar + 5, width = 100,
			text = title_of(window), font = { size = 13, weight = 600 },
			color = floating and colors.title or colors.hidden,
		}),
		buttons = {},
	}
	window.drawables:add(made.frame)
	window.drawables:add(made.title)
	for index, name in ipairs(BUTTON_ORDER) do
		local button = Drawable.rect({
			right = button_right(index), top = button_top(), width = BUTTON, height = BUTTON,
			radius = BUTTON // 2, z = 1,
			fill = floating and colors.buttons[name][1] or (colors.buttons[name][1]:sub(1, 7) .. "00"),
		})
		made.buttons[name] = button
		window.drawables:add(button)
	end
	decorations[id] = made
	return made
end

local function fade(color, shown)
	return Anim.tween(shown and color or (color:sub(1, 7) .. "00"), 220)
end

local function apply_style(window, style, content)
	local made = decoration(window)
	local floating = style == "floating"
	local border = style == "fullscreen" and 0 or settings.border
	if made.style ~= style then
		made.frame.top = Anim.spring(frame_top(style), settings.spring)
		made.frame.left, made.frame.right, made.frame.bottom = -border, -border, -border
		made.frame.visible = style ~= "fullscreen"
		made.title.color = fade(colors.title, floating)
		for name, button in pairs(made.buttons) do button.fill = fade(colors.buttons[name][1], floating) end
		made.style = style
	end
	local title_width = math.max(0, content.width - 20 - #BUTTON_ORDER * (BUTTON + BUTTON_GAP))
	made.title.width = title_width
	made.title.max_width = title_width
end

arrange.on_placed(apply_style)

local function set_focus_color(window, focused)
	local made = decorations[key(window)]
	if made then made.frame.fill = Anim.tween(focused and colors.frame_focused or colors.frame, 150) end
end

local function floating_hit(window, point)
	local content = arrange.drawn_rect(window)
	if not content then return nil end
	if not arrange.frame_for_content(content, "floating"):inset(-RESIZE_REACH):contains(point) then return nil end
	for index, name in ipairs(BUTTON_ORDER) do
		local x = content.x + content.width - button_right(index) - BUTTON
		local y = content.y + button_top()
		if Rect(x, y, BUTTON, BUTTON):inset(-3):contains(point) then return name end
	end
	local inner = content:inset(-settings.titlebar, 0, 0, 0)
	if inner:contains(point) then
		return point.y < content.y and "titlebar" or "content"
	end
	local vertical = point.y < inner.y and "top" or point.y >= inner.y + inner.height and "bottom" or nil
	local horizontal = point.x < inner.x and "left" or point.x >= inner.x + inner.width and "right" or nil
	if horizontal and not vertical then
		if point.y < inner.y + CORNER_REACH then vertical = "top" elseif point.y >= inner.y + inner.height - CORNER_REACH then vertical = "bottom" end
	elseif vertical and not horizontal then
		if point.x < inner.x + CORNER_REACH then horizontal = "left" elseif point.x >= inner.x + inner.width - CORNER_REACH then horizontal = "right" end
	end
	if vertical and horizontal then return "edge", vertical .. "_" .. horizontal end
	return "edge", vertical or horizontal
end

function windower.part_at(point)
	local windows = wm.windows:all()
	for index = #windows, 1, -1 do
		local window = windows[index]
		if window.box.visible and arrange.entry(window) then
			if arrange.is_floating(window) then
				local part, edges = floating_hit(window, point)
				if part then return window, part, edges end
			else
				local rect = arrange.drawn_rect(window)
				if rect and rect:contains(point) then return window, "content" end
			end
		end
	end
end

local snap_preview = Drawable.rect({
	left = 0, top = 0, width = 0, height = 0, z = 50, visible = false,
	fill = colors.snap_fill, border_width = 2, border_color = colors.snap_border, radius = 8,
})
wm.drawables:add(snap_preview)

local function show_snap_preview(frame, from)
	if not frame then
		snap_preview.visible = false
		return
	end
	if not snap_preview.visible then
		snap_preview.left, snap_preview.top = from.x, from.y
		snap_preview.width, snap_preview.height = from.width, from.height
		snap_preview.visible = true
	end
	snap_preview.left = Anim.spring(frame.x, settings.spring)
	snap_preview.top = Anim.spring(frame.y, settings.spring)
	snap_preview.width = Anim.spring(frame.width, settings.spring)
	snap_preview.height = Anim.spring(frame.height, settings.spring)
end

function windower.snap_zone(point)
	local output = wm.outputs:under(point)[1]
	if not output then return nil end
	local area = output:area()
	local right, bottom = area.x + area.width - 1, area.y + area.height - 1
	local high, low = point.y < area.y + SNAP_CORNER, point.y > bottom - SNAP_CORNER
	local zone
	if point.x <= area.x + SNAP_EDGE then
		zone = high and "top_left" or low and "bottom_left" or "left"
	elseif point.x >= right - SNAP_EDGE then
		zone = high and "top_right" or low and "bottom_right" or "right"
	elseif point.y <= area.y + SNAP_EDGE then
		zone = point.x < area.x + SNAP_CORNER and "top_left" or point.x > right - SNAP_CORNER and "top_right" or "maximized"
	end
	return zone, output
end

local EDGE_CURSORS = {
	top = "n-resize", bottom = "s-resize", left = "w-resize", right = "e-resize",
	top_left = "nw-resize", top_right = "ne-resize", bottom_left = "sw-resize", bottom_right = "se-resize",
}

local function cursor_shape_for(part, edges)
	if not part or part == "content" then return nil end
	if part == "edge" then return EDGE_CURSORS[edges] end
	return "default"
end

local function start_move(window, pointer, point)
	drag = { kind = "move", window = window, pointer = pointer, start = point, content = arrange.target_rect(window), moved = false }
	pointer:grab()
end

local function begin_moving(entry, window)
	drag.moved = true
	drag.pointer.cursor.shape = "move"
	if not entry.snap then return end
	local content, start = drag.content, drag.start
	local restore = entry.floating or content
	local share = (start.x - content.x) / math.max(1, content.width)
	drag.content = Rect(math.floor(start.x - share * restore.width), content.y, restore.width, restore.height)
	entry.snap = nil
	drag.content = arrange.set_floating(window, drag.content, true)
end

local function start_resize(window, pointer, point, edges)
	local entry = arrange.entry(window)
	local content = arrange.target_rect(window)
	if entry.snap then
		entry.snap = nil
		entry.floating = content
	end
	drag = { kind = "resize", window = window, pointer = pointer, start = point, content = content, edges = edges }
	pointer.cursor.shape = EDGE_CURSORS[edges]
	window.states:set("resizing", true)
	window.box.size = nil
	pointer:grab()
end

local function within_limits(length, minimum, maximum, floor)
	if minimum <= 0 then minimum = floor end
	if maximum > 0 then length = math.min(length, maximum) end
	return math.max(length, minimum)
end

local function resized_rect(window, content, edges, dx, dy)
	local minimum, maximum = window.min_size, window.max_size
	local function width(value) return within_limits(value, minimum.width, maximum.width, MINIMUM_WIDTH) end
	local function height(value) return within_limits(value, minimum.height, maximum.height, MINIMUM_HEIGHT) end
	local x, y, w, h = content.x, content.y, content.width, content.height
	if edges:find("left") then
		w = width(content.width - dx)
		x = content.x + content.width - w
	elseif edges:find("right") then
		w = width(content.width + dx)
	end
	if edges:find("top") then
		h = height(content.height - dy)
		y = content.y + content.height - h
	elseif edges:find("bottom") then
		h = height(content.height + dy)
	end
	return Rect(x, y, w, h)
end

local function update_drag(point)
	local window = drag.window
	local offset = point - drag.start
	local dx, dy = math.floor(offset.x), math.floor(offset.y)
	local entry = arrange.entry(window)
	if not entry then
		drag = nil
		return
	end
	if drag.kind == "move" then
		if not drag.moved then
			if math.abs(dx) + math.abs(dy) < DRAG_THRESHOLD then return end
			begin_moving(entry, window)
		end
		local rect = drag.content + Point(dx, dy)
		window.box.position = Point(rect.x, rect.y)
		entry.floating = rect
		local zone, output = windower.snap_zone(point)
		drag.zone, drag.output = zone, output
		if zone and output and arrange.mode_of(output) == "floating" then
			show_snap_preview(arrange.snap_frame(output, zone), arrange.frame_for_content(rect, "floating"))
		else
			show_snap_preview(nil)
		end
	else
		local rect = resized_rect(window, drag.content, drag.edges, dx, dy)
		window.box.position = Point(rect.x, rect.y)
		window:request_size({ width = rect.width, height = rect.height })
		entry.floating = rect
	end
end

local function finish_drag(point)
	local finished = drag
	drag = nil
	finished.pointer:ungrab()
	local _, part, edges = windower.part_at(point)
	finished.pointer.cursor.shape = cursor_shape_for(part, edges)
	show_snap_preview(nil)
	local window = finished.window
	local entry = arrange.entry(window)
	if not entry then return end
	if finished.kind == "resize" then
		window.states:set("resizing", false)
		arrange.set_floating(window, entry.floating, true, true)
		arrange.follow_committed_size(window)
		return
	end
	if not finished.moved then return end
	local output = wm.outputs:under(point)[1]
	if output and output ~= arrange.output_of(window) then
		arrange.move_to_output(window, output, { x = entry.floating.x, y = entry.floating.y })
	end
	if finished.zone and output and arrange.mode_of(output) == "floating" then
		arrange.set_snap(window, finished.zone, true)
	else
		arrange.set_floating(window, entry.floating, true)
	end
end

function windower.toggle_maximized(window)
	window = window or arrange.focused_window()
	if not window or not arrange.is_floating(window) then return end
	local entry = arrange.entry(window)
	arrange.set_snap(window, entry.snap ~= "maximized" and "maximized" or nil, true)
end

function windower.minimize(window)
	window = window or arrange.focused_window()
	if window then arrange.set_minimized(window, true) end
end

function windower.restore_minimized()
	local minimized = arrange.minimized_windows()
	local window = minimized[#minimized]
	if window then arrange.set_minimized(window, false) end
	return window
end

local button_actions = {
	close = function(window) window:close() end,
	maximize = windower.toggle_maximized,
	minimize = windower.minimize,
}

function windower.press_button(window, name)
	button_actions[name](window)
end

local function set_hovered(window, name)
	local same = hovered and window and hovered.window == window and hovered.name == name
	if same or (not hovered and not name) then return end
	if hovered then
		local made = decorations[key(hovered.window)]
		if made and made.style == "floating" then
			made.buttons[hovered.name].fill = Anim.tween(colors.buttons[hovered.name][1], 120)
		end
	end
	hovered = nil
	if window and name then
		local made = decorations[key(window)]
		if made and made.style == "floating" then
			made.buttons[name].fill = Anim.tween(colors.buttons[name][2], 120)
			hovered = { window = window, name = name }
		end
	end
end

wm.input:on("pointer_move", function(event)
	if arrange.overlay_open then
		event.pointer.cursor.shape = nil
		return
	end
	if drag then
		update_drag(event.position)
		return
	end
	local window, part, edges = windower.part_at(event.position)
	event.pointer.cursor.shape = cursor_shape_for(part, edges)
	set_hovered(window, button_actions[part or ""] and part or nil)
end)

local function quadrant_edges(window, point)
	local center = arrange.drawn_rect(window):center()
	local vertical = point.y < center.y and "top" or "bottom"
	local horizontal = point.x < center.x and "left" or "right"
	return vertical .. "_" .. horizontal
end

wm.input:on("pointer_button", function(event)
	if arrange.overlay_open then return end
	local pointer = event.pointer
	local point = pointer:position()
	if event.state ~= "Pressed" then
		if drag then
			event:prevent_default()
			finish_drag(point)
		elseif pressed_button then
			event:prevent_default()
			local window, part = windower.part_at(point)
			local wanted = pressed_button
			pressed_button = nil
			if window == wanted.window and part == wanted.name then windower.press_button(window, part) end
		end
		return
	end
	if drag then return end
	local left, right = event.button == Button.Left, event.button == Button.Right
	local window, part, edges = windower.part_at(point)

	if event.modifiers.super and (left or right) then
		local under = window or wm.windows:under(point)
		if under and arrange.entry(under) and arrange.is_floating(under) then
			event:prevent_default()
			arrange.focus(under)
			if left then start_move(under, pointer, point) else start_resize(under, pointer, point, quadrant_edges(under, point)) end
			return
		end
	end

	if not window then
		local target = wm.input:target_under(point)
		if target and target.kind == "window" and arrange.entry(target) then arrange.focus(target) end
		return
	end
	arrange.focus(window)
	if part == "content" then return end
	event:prevent_default()
	if not left then return end
	if button_actions[part] then
		pressed_button = { window = window, name = part }
	elseif part == "titlebar" then
		local now = Timer.now()
		if last_titlebar_click and last_titlebar_click.window == window and now - last_titlebar_click.time < DOUBLE_CLICK_MS then
			last_titlebar_click = nil
			windower.toggle_maximized(window)
		else
			last_titlebar_click = { window = window, time = now }
			start_move(window, pointer, point)
		end
	elseif part == "edge" then
		start_resize(window, pointer, point, edges)
	end
end)

wm.windows:on("new_window", function(window)
	window:on("title_changed", function()
		local made = decorations[key(window)]
		if made then made.title.text = title_of(window) end
	end)
	window:on("focus", function(_, _, focused) set_focus_color(window, focused) end)
	window:on("closed", function()
		decorations[key(window)] = nil
		if drag and drag.window == window then
			drag.pointer:ungrab()
			drag.pointer.cursor.shape = nil
			drag = nil
			show_snap_preview(nil)
		end
	end)
	window:on("maximize_request", function()
		if arrange.is_floating(window) then arrange.set_snap(window, "maximized", true) end
	end)
	window:on("unmaximize_request", function()
		if arrange.is_floating(window) then arrange.set_snap(window, nil, true) end
	end)
	window:on("minimize_request", function() arrange.set_minimized(window, true) end)
	window:on("unminimize_request", function() arrange.set_minimized(window, false) end)
	window:on("move_request", function(_, request)
		if drag or not arrange.is_floating(window) then return end
		start_move(window, request.pointer, request.pointer:position())
	end)
	window:on("resize_request", function(_, request)
		if drag or not arrange.is_floating(window) or not request.edges or request.edges == "none" then return end
		start_resize(window, request.pointer, request.pointer:position(), request.edges)
	end)
end)

function windower.decoration(window)
	return decorations[key(window)]
end

function windower.dragging()
	return drag ~= nil
end

return windower
