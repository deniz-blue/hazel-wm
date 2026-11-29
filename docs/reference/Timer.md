# Class `Timer`

A callback scheduled with `Timer.after` or `Timer.every`. The returned handle cancels it.

Timers run on Hazel's event loop, at the first pass at or after their time. The loop passes at least every 20 ms, so a timer can run up to about that much late when nothing else is happening. Each callback gets no arguments and runs with its own [instruction budget](./instruction-budget); an error in it is logged.

A reload drops every timer of the old config. Their callbacks never run again, so the new config starts its own.

## Functions

### `Timer.after(delay_ms: number, callback: function) -> Timer` {#after}

Runs `callback` once, `delay_ms` milliseconds from now. A negative delay counts as 0, and fractions of a millisecond are dropped.

A delay of 0 runs the callback on the next pass of the loop, after the current event is done. `test/map.lua` uses that to rebuild its view once an output has been removed:

```lua
wm.outputs:on("removed", function()
	Timer.after(0, function()
		print("outputs left:", wm.outputs:count())
	end)
end)
```

### `Timer.every(interval_ms: number, callback: function) -> Timer` {#every}

Runs `callback` every `interval_ms` milliseconds until the timer is cancelled. The next run is planned from when the callback ran, so a run that comes late shifts the ones after it instead of causing a burst. An interval of 0 counts as 1 ms.

An error in the callback is logged and the timer keeps going.

```lua
local seconds = 0
local ticker = Timer.every(1000, function()
	seconds = seconds + 1
end)
Timer.after(5000, function() ticker:cancel() end)
```

### `Timer.now() -> integer` {#now}

Milliseconds since Hazel started, the clock timers use. It keeps counting across reloads. Use it to time things between events, such as a double click:

```lua
local last_click_ms
local function is_double_click()
	local now = Timer.now()
	local double = last_click_ms ~= nil and now - last_click_ms < 400
	last_click_ms = not double and now or nil
	return double
end
```

Animations read a different clock, the frame clock; see [Animated](./Animated#how-values-move).

## Methods

### `timer:cancel() -> boolean` {#cancel}

Stops the timer. True when it was still waiting, false when a one-shot timer has already run or the timer was cancelled before. A repeating timer can cancel itself from its own callback.
