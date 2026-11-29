# Class `LockSurface`

One surface of the lock client, from [`wm.session_lock:surfaces()`](./SessionLock#surfaces). The lock client makes one for each output.

```lua
for _, surface in ipairs(wm.session_lock:surfaces()) do
	print(surface:output().name, surface:has_buffer())
end
```

## Methods

### `surface:output() -> Output` {#output}

The output the surface covers. Hazel sizes the surface to it.

### `surface:has_buffer() -> boolean` {#has_buffer}

Whether the lock client has drawn on it yet. The session counts as `"locked"` only when the surface on every output has.
