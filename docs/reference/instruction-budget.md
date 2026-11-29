# Instruction budget

A limit on how many Lua instructions one call from Hazel into Lua may run, so a loop that never ends cannot freeze the compositor.

## What has a budget

Each of these calls gets `wm.instruction_budget` instructions, 500000 by default:

- loading the config;
- each event handler, one at a time;
- each timer callback;
- each `Process` and clipboard callback;
- each chunk from the [socket](./socket).

Calls made while another call is running share the outer call's budget. That happens, for example, when a handler assigns a property and the assignment fires another event whose handler runs straight away.

Only Lua instructions count, not time spent inside Hazel's own functions. They are counted in steps of 1000, so a call can run up to 999 instructions past the limit before it is stopped.

The default stops `while true do end` in about 3 ms and leaves plenty of room for layout code: building and sorting 2000 small tables takes about 160000 instructions.

## Running over

A call that runs over is stopped with an error like `timer ran over its instruction budget of 500000 (wm.instruction_budget) and was stopped`, followed by the traceback of where it was. The error is logged, or for a socket chunk sent back.

Nothing is unregistered: the handler or timer runs again the next time, with a fresh budget. `pcall`, `xpcall` and coroutines cannot catch running over; the error passes through them.

Then `overrun` fires once on `wm`, with a budget of its own. An `overrun` handler that runs over does not fire `overrun` again.

```lua
wm:on("overrun", function(info)
	local where = info.traceback:match("stack traceback:\n%s*([^\n]*)") or info.traceback
	print("stopped " .. info.source .. " at " .. where)
end)
```

A config load that runs over fails like any other load error: after a reload the previous config keeps running, and at start Hazel runs with no config.

## Changing it

Assign `wm.instruction_budget` from the config. The least it takes is 1000; less raises an error. Every load starts at the default again, so set it at the top of the config if a startup step needs more.

```lua
wm.instruction_budget = 2000000
```
