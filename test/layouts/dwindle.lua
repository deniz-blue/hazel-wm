local dwindle = { name = "dwindle" }

function dwindle.new_state()
	return { ratios = {} }
end

function dwindle.arrange(area, count, state, gap)
	local rects = {}
	local rest = area
	for index = 1, count - 1 do
		local axis = rest.width >= rest.height and "horizontal" or "vertical"
		rects[index], rest = rest:split(axis, state.ratios[index] or 0.5, gap)
	end
	if count > 0 then rects[count] = rest end
	return rects
end

function dwindle.resize(state, index, count, amount)
	if count < 2 then return end
	local split_index, sign = index, 1
	if index >= count then split_index, sign = count - 1, -1 end
	local ratio = (state.ratios[split_index] or 0.5) + sign * amount
	state.ratios[split_index] = math.max(0.1, math.min(0.9, ratio))
end

return dwindle
