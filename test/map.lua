local arrange = require("arrange")

local map = {}

local MARGIN, SNAP_SCREEN_PIXELS = 48, 16
local ZOOM_STEP, PAN_STEP = 1.25, 80
local SCROLL_PIXELS_PER_ZOOM_STEP = 15
local MINIMUM_SCALE, MAXIMUM_SCALE = 0.03, 2
local CAMERA_EASING = 0.3
local LINES_PER_LABEL = 3
local WINDOW_Z_STEP = 4
local OUTPUT_LABEL_HEIGHT_SHARE = 3
local OUTPUT_LABEL_FONT, OUTPUT_LABEL_SMALLEST = { size = 12, weight = 700 }, 8
local WINDOW_LABEL_FONT, WINDOW_LABEL_SMALLEST = { size = 11, weight = 600 }, 7

map.colors = {
	backdrop = "#0b0e14e6",
	output = "#2e3440ff",
	output_border = "#81a1c1ff",
	output_dragged = "#88c0d0ff",
	label = "#d8dee9ff",
	label_backing = "#0b0e14c8",
	hint = "#a0a8b8ff",
	window_border = "#0b0e14ff",
	window_dragged = "#eceff4ff",
	window_title = "#0b0e14ff",
	windows = { "#88c0d0ff", "#a3be8cff", "#ebcb8bff", "#d08770ff", "#b48eadff", "#8fbcbbff", "#81a1c1ff", "#bf616aff" },
}
local colors = map.colors

local camera = { x = 0, y = 0, scale = 0.25 }
local goal = { x = 0, y = 0, scale = 0.25 }
local opened = false
local items
local drag
local pinch_base
local grabbed
local stop_tick

local function seat() return wm.input.seats:get(1) end
local function key(window) return tostring(window.id) end

local function set(drawable, field, value)
	local last = drawable.last
	if last[field] ~= value then
		last[field] = value
		drawable.value[field] = value
	end
end

local function make(constructor, spec)
	local drawable = { value = constructor(spec), last = {} }
	items.all[#items.all + 1] = drawable
	return drawable
end

local measured = {}

local function measure(text, font, max_width)
	local key = font.size .. " " .. font.weight .. " " .. (max_width or "-") .. " " .. text
	local metrics = measured[key]
	if not metrics then
		metrics = Text.measure(text, font, max_width, { wrap = true })
		measured[key] = metrics
	end
	return metrics
end

local function breaks_between_words(text, shown)
	local position = 1
	for line in shown:gmatch("[^\n]+") do
		local first, last = text:find(line, position, true)
		if not first then return false end
		local after = text:sub(last + 1, last + 1)
		if after ~= "" and after ~= " " and not line:find("[/%-]$") then return false end
		position = last + 1
	end
	return true
end

local function label_layout(text, font, smallest, width, height)
	for _, may_break_words in ipairs({ false, true }) do
		for size = font.size, smallest, -1 do
			local sized = { size = size, weight = font.weight }
			if measure("M", sized).height > height then break end
			local metrics = measure(text, sized, width)
			local _, breaks = metrics.text:gsub("\n", "")
			if breaks < LINES_PER_LABEL and metrics.height <= height and (may_break_words or breaks_between_words(text, metrics.text)) then
				return { font = sized, width = math.ceil(metrics.width), height = metrics.height, max_width = width }
			end
		end
	end
	return nil
end

local function new_label(font, smallest, color)
	local label = { font = font, smallest = smallest }
	label.drawable = make(Drawable.text, { left = 0, top = 0, z = 0, layer = "overlay", text = "", font = font, color = color, wrap = true })
	return label
end

local function fit_label(label, text, width, height)
	width, height = math.floor(width), math.floor(height)
	local key = text .. "|" .. width .. "|" .. height
	if label.key ~= key then
		label.key, label.text = key, text
		label.layout = label_layout(text, label.font, label.smallest, width, height)
	end
	return label.layout
end

local function show_label(label, left, top, z)
	local layout = label.layout
	set(label.drawable, "visible", layout ~= nil)
	if layout then
		set(label.drawable, "text", label.text)
		set(label.drawable, "font", layout.font)
		set(label.drawable, "max_width", layout.max_width)
		set(label.drawable, "left", left)
		set(label.drawable, "top", top)
		set(label.drawable, "z", z)
	end
end

local function attach_everywhere()
	for _, output in ipairs(wm.outputs:all()) do
		for _, drawable in ipairs(items.all) do
			if not drawable.attached_to[output.name] then
				output.drawables:add(drawable.value)
				drawable.attached_to[output.name] = true
			end
		end
	end
end

local function detach_everywhere(drawables)
	for _, output in ipairs(wm.outputs:all()) do
		for _, drawable in ipairs(drawables) do output.drawables:remove(drawable.value) end
	end
end

local function camera_offset()
	return Point(camera.x, camera.y)
end

local function to_screen(rect)
	return rect * camera.scale + camera_offset()
end

local function local_point(point)
	local output = wm.outputs:under(point)[1] or wm.outputs:get(1)
	local area = output:area()
	return point - Point(area.x, area.y)
end

local function to_map(screen)
	return (screen - camera_offset()) * (1 / camera.scale)
end

local function output_rect(output)
	if drag and drag.kind == "output" and drag.output == output then return drag.rect end
	return output:area()
end

local function window_rect(window)
	if drag and drag.kind == "window" and drag.window == window then return drag.rect end
	local rect = arrange.drawn_rect(window)
	if not rect then return nil end
	if drag and drag.kind == "output" and arrange.output_of(window) == drag.output then
		local area = drag.output:area()
		rect = rect + Point(drag.rect.x - area.x, drag.rect.y - area.y)
	end
	return rect
end

local function shown_windows()
	local result = {}
	for _, window in ipairs(arrange.windows()) do
		if window.box.visible and window.has_content then result[#result + 1] = window end
	end
	return result
end

local function window_label(window)
	local parts = {}
	if window.app_id then parts[#parts + 1] = window.app_id end
	if window.title and window.title ~= window.app_id then parts[#parts + 1] = window.title end
	return table.concat(parts, "  ")
end

local function hint_text()
	return string.format("map %d%%   drag empty space: pan   scroll, + - or pinch: zoom   0: fit   drag an output or a window to move it   Esc: close",
		math.floor(goal.scale * 100 + 0.5))
end

local function build_windows()
	if items.windows then
		local old = {}
		for _, item in pairs(items.windows) do
			for _, drawable in ipairs({ item.picture, item.rect, item.title_backing, item.title.drawable }) do old[#old + 1] = drawable end
		end
		detach_everywhere(old)
		local kept = {}
		for _, drawable in ipairs(items.all) do
			if not drawable.window_part then kept[#kept + 1] = drawable end
		end
		items.all = kept
	end
	items.windows = {}
	items.window_ids = {}
	for index, window in ipairs(shown_windows()) do
		local color = colors.windows[(window.id - 1) % #colors.windows + 1]
		local picture = make(Drawable.window, { window = window, left = 0, top = 0, width = 1, height = 1, z = 0, layer = "overlay" })
		local rect = make(Drawable.rect, {
			left = 0, top = 0, width = 1, height = 1, z = 0, layer = "overlay",
			border_width = 1, border_color = colors.window_border, radius = 3,
		})
		local title_backing = make(Drawable.rect, { left = 0, top = 0, width = 1, height = 1, z = 0, layer = "overlay", fill = color, radius = 3 })
		local title = new_label(WINDOW_LABEL_FONT, WINDOW_LABEL_SMALLEST, colors.window_title)
		for _, drawable in ipairs({ picture, rect, title_backing, title.drawable }) do
			drawable.window_part, drawable.attached_to = true, {}
		end
		items.windows[key(window)] = { window = window, picture = picture, rect = rect, title_backing = title_backing, title = title }
		items.window_ids[#items.window_ids + 1] = key(window)
	end
end

local function build()
	items = { all = {}, outputs = {} }
	measured = {}
	items.backdrop = make(Drawable.rect, { left = 0, right = 0, top = 0, bottom = 0, z = 0, layer = "overlay", fill = colors.backdrop })
	items.hint = make(Drawable.text, {
		left = 16, bottom = 14, z = 1, layer = "overlay", text = hint_text(), font = { size = 12 }, color = colors.hint,
	})
	for _, output in ipairs(wm.outputs:all()) do
		items.outputs[output.name] = {
			output = output,
			rect = make(Drawable.rect, {
				left = 0, top = 0, width = 1, height = 1, z = 2, layer = "overlay",
				fill = colors.output, border_width = 2, border_color = colors.output_border, radius = 4,
			}),
			label_backing = make(Drawable.rect, {
				left = 0, top = 0, width = 1, height = 1, z = 900, layer = "overlay", fill = colors.label_backing, radius = 3,
			}),
			label = new_label(OUTPUT_LABEL_FONT, OUTPUT_LABEL_SMALLEST, colors.label),
		}
	end
	for _, drawable in ipairs(items.all) do drawable.attached_to = {} end
	build_windows()
	attach_everywhere()
end

local function windows_changed()
	local shown = shown_windows()
	if #shown ~= #items.window_ids then return true end
	for index, window in ipairs(shown) do
		if items.window_ids[index] ~= key(window) then return true end
	end
	return false
end

local function sync()
	for _, field in ipairs({ "x", "y", "scale" }) do
		camera[field] = camera[field] + (goal[field] - camera[field]) * CAMERA_EASING
		if math.abs(goal[field] - camera[field]) < (field == "scale" and 0.0005 or 0.5) then camera[field] = goal[field] end
	end
	if windows_changed() then
		build_windows()
		attach_everywhere()
	end
	set(items.hint, "text", hint_text())
	for _, item in pairs(items.outputs) do
		local area = output_rect(item.output)
		local screen = to_screen(area)
		local dragged = drag and drag.kind == "output" and drag.output == item.output
		set(item.rect, "left", screen.x)
		set(item.rect, "top", screen.y)
		set(item.rect, "width", screen.width)
		set(item.rect, "height", screen.height)
		set(item.rect, "border_color", dragged and colors.output_dragged or colors.output_border)
		set(item.rect, "z", dragged and 1000 or 2)
		local text = string.format("%s  %dx%d at %d,%d", item.output.name, area.width, area.height, area.x, area.y)
		local layout = fit_label(item.label, text, screen.width - 16, screen.height / OUTPUT_LABEL_HEIGHT_SHARE)
		set(item.label_backing, "visible", layout ~= nil)
		if layout then
			local backing_top = screen.y + screen.height - 4 - (layout.height + 3)
			set(item.label_backing, "left", screen.x + 4)
			set(item.label_backing, "top", backing_top)
			set(item.label_backing, "width", layout.width + 8)
			set(item.label_backing, "height", layout.height + 3)
			set(item.label_backing, "z", dragged and 1900 or 900)
			show_label(item.label, screen.x + 8, backing_top + 1, dragged and 1901 or 901)
		else
			show_label(item.label, 0, 0, 0)
		end
	end
	for index, id in ipairs(items.window_ids) do
		local item = items.windows[id]
		local rect = window_rect(item.window)
		if rect then
			local screen = to_screen(rect)
			local dragged = drag and drag.window == item.window
			local lifted = dragged or (drag and drag.kind == "output" and arrange.output_of(item.window) == drag.output)
			local z = (lifted and 1001 or 10) + index * WINDOW_Z_STEP
			for _, drawable in ipairs({ item.picture, item.rect }) do
				set(drawable, "left", screen.x)
				set(drawable, "top", screen.y)
				set(drawable, "width", screen.width)
				set(drawable, "height", screen.height)
			end
			set(item.picture, "z", z)
			set(item.rect, "border_color", dragged and colors.window_dragged or colors.window_border)
			set(item.rect, "border_width", dragged and 2 or 1)
			set(item.rect, "z", z + 1)
			local layout = fit_label(item.title, window_label(item.window), screen.width - 12, screen.height - 8)
			set(item.title_backing, "visible", layout ~= nil)
			if layout then
				set(item.title_backing, "left", screen.x + 2)
				set(item.title_backing, "top", screen.y + 2)
				set(item.title_backing, "width", layout.width + 8)
				set(item.title_backing, "height", layout.height + 3)
				set(item.title_backing, "z", z + 2)
			end
			show_label(item.title, screen.x + 6, screen.y + 3, z + 3)
		end
	end
end

local function layout_bounds()
	local bounds
	for _, output in ipairs(wm.outputs:all()) do
		local area = output:area()
		bounds = bounds and bounds:merge(area) or area
	end
	return bounds
end

function map.fit()
	local bounds = layout_bounds()
	local view
	for _, output in ipairs(wm.outputs:all()) do
		local area = output:area()
		if not view or area.width * area.height < view.width * view.height then view = area end
	end
	local scale = math.min((view.width - 2 * MARGIN) / bounds.width, (view.height - 3 * MARGIN) / bounds.height)
	goal.scale = math.max(MINIMUM_SCALE, math.min(MAXIMUM_SCALE, scale))
	goal.x = math.floor((view.width - bounds.width * goal.scale) / 2 - bounds.x * goal.scale)
	goal.y = math.floor((view.height - bounds.height * goal.scale) / 2 - bounds.y * goal.scale)
end

function map.zoom(factor, around)
	around = around or local_point(seat():pointer():position())
	local anchor = { x = (around.x - goal.x) / goal.scale, y = (around.y - goal.y) / goal.scale }
	goal.scale = math.max(MINIMUM_SCALE, math.min(MAXIMUM_SCALE, goal.scale * factor))
	goal.x = around.x - anchor.x * goal.scale
	goal.y = around.y - anchor.y * goal.scale
end

function map.pan(dx, dy)
	goal.x, goal.y = goal.x + dx, goal.y + dy
	camera.x, camera.y = camera.x + dx, camera.y + dy
end

function map.camera()
	return { x = goal.x, y = goal.y, scale = goal.scale }
end

function map.is_open() return opened end

function map.open()
	if opened then return end
	opened = true
	arrange.overlay_open = true
	map.fit()
	camera.x, camera.y, camera.scale = goal.x, goal.y, goal.scale * 0.85
	build()
	sync()
	grabbed = seat():pointer()
	if grabbed then grabbed:grab() end
	stop_tick = wm:on("tick", sync)
end

function map.close()
	if not opened then return end
	opened = false
	arrange.overlay_open = false
	drag = nil
	stop_tick()
	detach_everywhere(items.all)
	items = nil
	if grabbed then grabbed:ungrab() end
	grabbed = nil
end

function map.toggle()
	if opened then map.close() else map.open() end
end

function map.item_at(screen)
	local point = to_map(screen)
	for index = #items.window_ids, 1, -1 do
		local item = items.windows[items.window_ids[index]]
		local rect = window_rect(item.window)
		if rect and rect:contains(point) then return "window", item.window, rect, point end
	end
	for _, output in ipairs(wm.outputs:all()) do
		local rect = output_rect(output)
		if rect:contains(point) then return "output", output, rect, point end
	end
	return "background", nil, nil, point
end

local function snapped_output_rect(output, rect)
	local threshold = SNAP_SCREEN_PIXELS / goal.scale
	local best_x, best_y
	for _, other in ipairs(wm.outputs:all()) do
		if other ~= output then
			local area = other:area()
			for _, x in ipairs({ area.x - rect.width, area.x + area.width, area.x, area.x + area.width - rect.width }) do
				local distance = math.abs(x - rect.x)
				if distance <= threshold and (not best_x or distance < math.abs(best_x - rect.x)) then best_x = x end
			end
			for _, y in ipairs({ area.y - rect.height, area.y + area.height, area.y, area.y + area.height - rect.height }) do
				local distance = math.abs(y - rect.y)
				if distance <= threshold and (not best_y or distance < math.abs(best_y - rect.y)) then best_y = y end
			end
		end
	end
	return rect + Point((best_x or rect.x) - rect.x, (best_y or rect.y) - rect.y)
end

local function output_at_map_point(point)
	for _, output in ipairs(wm.outputs:all()) do
		if output:area():contains(point) then return output end
	end
end

local function finish_drag()
	local finished = drag
	drag = nil
	if finished.kind == "output" then
		local area = finished.output:area()
		if finished.rect.x ~= area.x or finished.rect.y ~= area.y then
			finished.output.position = Point(finished.rect.x, finished.rect.y)
		end
	elseif finished.kind == "window" then
		local target = output_at_map_point(finished.rect:center()) or output_at_map_point(finished.pointer_map)
		if target then
			arrange.move_to_output(finished.window, target, Point(finished.rect.x, finished.rect.y))
		end
	end
end

wm.input:on("pointer_button", function(event)
	if not opened then return end
	event:prevent_default()
	if event.button ~= Button.Left then return end
	local screen = local_point(event.pointer:position())
	if event.state ~= "Pressed" then
		if drag then finish_drag() end
		return
	end
	local kind, thing, rect, point = map.item_at(screen)
	if kind == "background" then
		drag = { kind = "pan", last = screen }
	else
		drag = {
			kind = kind, output = kind == "output" and thing or nil, window = kind == "window" and thing or nil,
			rect = rect, from = rect, start = point, pointer_map = point,
		}
	end
end)

wm.input:on("pointer_move", function(event)
	if not opened or not drag then return end
	local screen = local_point(event.position)
	if drag.kind == "pan" then
		map.pan(screen.x - drag.last.x, screen.y - drag.last.y)
		drag.last = screen
		return
	end
	local point = to_map(screen)
	drag.pointer_map = point
	drag.rect = drag.from + (point - drag.start)
	if drag.kind == "output" then
		drag.rect = snapped_output_rect(drag.output, drag.rect)
	end
end)

wm.input:on("pointer_scroll", function(event)
	if not opened then return end
	event:prevent_default()
	if event.delta.y ~= 0 then map.zoom(ZOOM_STEP ^ (-event.delta.y / SCROLL_PIXELS_PER_ZOOM_STEP)) end
end)

wm.input:on("pointer_gesture", function(event)
	if not opened or event.kind ~= "pinch" then return end
	event:prevent_default()
	if event.phase == "begin" then
		pinch_base = goal.scale
	elseif event.phase == "update" and pinch_base then
		map.zoom(pinch_base * event.scale / goal.scale)
	else
		pinch_base = nil
	end
end)

wm.input:on("key", function(event)
	if not opened then return end
	event:prevent_default()
	if event.state ~= "Pressed" then return end
	local key_pressed = event.raw_key
	if key_pressed == Key.Escape then
		map.close()
	elseif key_pressed == Key.equal or key_pressed == Key.plus or key_pressed == Key.KP_Add then
		map.zoom(ZOOM_STEP)
	elseif key_pressed == Key.minus or key_pressed == Key.KP_Subtract then
		map.zoom(1 / ZOOM_STEP)
	elseif key_pressed == Key["0"] then
		map.fit()
	elseif key_pressed == Key.Left then
		map.pan(PAN_STEP, 0)
	elseif key_pressed == Key.Right then
		map.pan(-PAN_STEP, 0)
	elseif key_pressed == Key.Up then
		map.pan(0, PAN_STEP)
	elseif key_pressed == Key.Down then
		map.pan(0, -PAN_STEP)
	end
end)

local function rebuild()
	if not opened then return end
	detach_everywhere(items.all)
	build()
end
wm.outputs:on("added", rebuild)
wm.outputs:on("removed", function(removed)
	if not opened then return end
	detach_everywhere(items.all)
	items.outputs[removed.name] = nil
	Timer.after(0, rebuild)
end)

return map
