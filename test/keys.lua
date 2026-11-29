local arrange = require("arrange")
local windower = require("windower")
local map = require("map")

local keys = {}

local bindings = {}

function keys.bind(modifiers, name, action, works_over_map)
	local wanted = {}
	for modifier in modifiers:gmatch("%a+") do wanted[modifier] = true end
	bindings[#bindings + 1] = { modifiers = wanted, key = Key[name], action = action, works_over_map = works_over_map }
end

local function matches(binding, event)
	if event.raw_key ~= binding.key then return false end
	for _, modifier in ipairs({ "super", "shift", "ctrl", "alt" }) do
		if (binding.modifiers[modifier] or false) ~= event.modifiers[modifier] then return false end
	end
	return true
end

wm.input:on("key", function(event)
	if wm.is_session_locked or event.shortcuts_inhibited then return end
	local map_open = map.is_open()
	for _, binding in ipairs(bindings) do
		if matches(binding, event) and (binding.works_over_map or not map_open) then
			event:prevent_default()
			if event.state == "Pressed" then binding.action() end
			return
		end
	end
end)

local function close_focused()
	local window = arrange.focused_window()
	if window then window:close() end
end

local function toggle_fullscreen()
	local window = arrange.focused_window()
	if window then arrange.set_fullscreen(window, not arrange.entry(window).fullscreen) end
end

local directions = { h = "left", j = "down", k = "up", l = "right", Left = "left", Down = "down", Up = "up", Right = "right" }

function keys.default_bindings(terminal)
	keys.bind("super", "Return", function() Process.spawn(terminal or "foot") end)
	keys.bind("super", "q", close_focused)
	keys.bind("super", "space", function() arrange.cycle_mode() end)
	for name, direction in pairs(directions) do
		keys.bind("super", name, function() arrange.focus_direction(direction) end)
		keys.bind("super shift", name, function() arrange.swap_direction(direction) end)
	end
	keys.bind("super ctrl", "l", function() arrange.resize_split(0.05) end)
	keys.bind("super ctrl", "h", function() arrange.resize_split(-0.05) end)
	keys.bind("super", "minus", function() arrange.change_gaps(-4) end)
	keys.bind("super", "equal", function() arrange.change_gaps(4) end)
	keys.bind("super", "f", function() windower.toggle_maximized() end)
	keys.bind("super shift", "f", toggle_fullscreen)
	keys.bind("super", "n", function() windower.minimize() end)
	keys.bind("super shift", "n", function() windower.restore_minimized() end)
	keys.bind("super", "o", map.toggle, true)
	keys.bind("super shift", "r", function() wm:reload() end)
end

return keys
