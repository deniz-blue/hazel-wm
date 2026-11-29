local arrange = require("arrange")
local windower = require("windower")
local map = require("map")
local keys = require("keys")

local hazel = {
	arrange = arrange,
	windower = windower,
	map = map,
	keys = keys,
}

function hazel.setup(options)
	options = options or {}
	for name, value in pairs(options.arrange or {}) do arrange.settings[name] = value end
	keys.default_bindings(options.terminal)
	return hazel
end

return hazel
