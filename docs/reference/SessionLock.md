# Class `SessionLock`

The lock screen, as [`wm.session_lock`](./Wm#session_lock).

The config doesn't lock the session itself. A lock client such as swaylock does, usually started from a key binding:

```lua
wm.session_lock.backdrop_color = "#1d2021"
wm.input:on("key", function(event)
	if event.pressed and event.modifiers.super and event.raw_key == Key.l and not wm.is_session_locked then
		Process.spawn("swaylock", {})
	end
end)
```

While the session is locked or locking:

- Hazel draws only the lock client's surfaces on a backdrop, and the cursor.
- Pointer and keyboard go to the lock client. [`seat:focus`](./Seat#focus) does nothing.
- Input events still reach the config first. `prevent_default()` keeps one from the lock client.
- A second lock client is turned away, unless the first one died after locking. The session then stays locked on the backdrop until a new one takes over.
- A lock client can give up while the session is still `"locking"`. The session then unlocks and [`session_unlocked`](./Wm#session_unlocked) fires. If it was taking over from one that died, the session stays locked.

When the lock client unlocks, no seat has keyboard focus. Give it back in [`wm`](./Wm#session_unlocked)'s `session_unlocked` event:

```lua
wm:on("session_unlocked", function()
	local top = wm.windows[#wm.windows]
	if top and top.box.visible then wm.input.seats:default():focus(top) end
end)
```

## Properties

### `wm.session_lock.backdrop_color: Color | string | Animated` <Badge type="tip" text="kept on reload" /> {#backdrop_color}

The colour behind the lock surfaces. It shows on an output until its lock surface draws, and everywhere if the lock client dies. Reads back as an [Animated](./Animated).

- Default: black.
- It stays set across locks.

**Errors** for a string that isn't `#rrggbb` or `#rrggbbaa`.

### `wm.session_lock.state: "unlocked" | "locking" | "locked"` <Badge type="info" text="read only" /> {#state}

Where the lock is.

- `"locking"`: a lock client has asked, and not every output shows a lock surface that has drawn yet.
- `"locked"`: every output does. [`session_locked`](./Wm#session_locked) fires on the change.
- [`wm.is_session_locked`](./Wm#is_session_locked) is true in both.

```lua
local fully_locked = wm.session_lock.state == "locked"
```

### `wm.session_lock.surfaces: LockSurface[]` <Badge type="info" text="read only" /> {#surfaces}

The lock client's surfaces that still exist, usually one per output. Each is the size of its output.

- Empty when unlocked.
