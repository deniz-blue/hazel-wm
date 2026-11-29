# SessionLock

While the session is locked or locking, Rust draws only the lock surfaces on a backdrop, sends pointer and keyboard focus to the lock client and ignores `seat:focus`. Every input event still reaches Lua first; `prevent_default()` keeps one from the lock client.

- `wm.session_lock:state() -> "unlocked"|"locking"|"locked"`
- `wm.session_lock:surfaces() -> LockSurface[]`
- `wm.session_lock:set_backdrop_color(color: string) -> nil`: `#rrggbb` or `#rrggbbaa`, black until set
