# Class `SessionLock`

The state of the screen lock, as [`wm.session_lock`](./Wm).

Lua doesn't lock the session itself. A lock client such as swaylock does, through ext-session-lock-v1, and the config usually starts one from a key binding:

```lua
wm.session_lock:set_backdrop_color("#1d2021")
wm.input:on("key", function(event)
	if event.state == "Pressed" and event.modifiers.super and event.raw_key == Key.l and not wm.is_session_locked then
		Process.spawn("swaylock", {})
	end
end)
```

While the session is locked or locking, Hazel draws only the lock surfaces on a backdrop, and the cursor. It sends pointer and keyboard focus to the lock client and ignores `seat:focus`. Every input event still reaches Lua first; `prevent_default()` keeps one from the lock client.

A second lock client is turned away while the session is locked or locking, unless the first one died. Then the session stays locked, showing the backdrop, and a new lock client can take over.

When the lock client unlocks, every seat loses its keyboard focus. Give it back in a `session_unlocked` handler on [`wm`](./Wm):

```lua
wm:on("session_unlocked", function()
	local top = wm.windows:get(wm.windows:count())
	if top and top.box.visible then seat:focus(top) end
end)
```

## Methods

### `wm.session_lock:state() -> "unlocked" | "locking" | "locked"` {#state}

`"locking"` from the moment a lock client asks until every output shows a lock surface that has drawn something. Then it is `"locked"`, and `wm:on("session_locked")` fires. [`wm.is_session_locked`](./Wm) is true in both.

```lua
local fully_locked = wm.session_lock:state() == "locked"
```

### `wm.session_lock:surfaces() -> LockSurface[]` {#surfaces}

The lock client's surfaces that still exist, usually one per output. Empty when unlocked. Each is sized to its output.

### `wm.session_lock:set_backdrop_color(color: string) -> nil` {#set_backdrop_color}

The colour drawn behind the lock surfaces, as `#rrggbb` or `#rrggbbaa`. It shows on an output until its lock surface has drawn, and on every output if the lock client dies. Black until set. Anything else raises an error.

The colour stays set across locks and reloads.
