local master = { name = "master" }

function master.new_state()
	return { ratio = 0.55, masters = 1 }
end

local function column(area, count, gap)
	local rects = {}
	local free = math.max(0, area.height - gap * (count - 1))
	local y = area.y
	for index = 1, count do
		local height = math.floor(free * index / count) - math.floor(free * (index - 1) / count)
		rects[index] = Rect(area.x, y, area.width, height)
		y = y + height + gap
	end
	return rects
end

function master.arrange(area, count, state, gap)
	local masters = math.min(state.masters, count)
	if masters == count then return column(area, count, gap) end
	local left, right = area:split("horizontal", state.ratio, gap)
	local rects = column(left, masters, gap)
	for _, rect in ipairs(column(right, count - masters, gap)) do rects[#rects + 1] = rect end
	return rects
end

function master.resize(state, index, count, amount)
	if count <= state.masters then return end
	local sign = index <= state.masters and 1 or -1
	state.ratio = math.max(0.1, math.min(0.9, state.ratio + sign * amount))
end

function master.change_masters(state, amount)
	state.masters = math.max(1, state.masters + amount)
end

return master
