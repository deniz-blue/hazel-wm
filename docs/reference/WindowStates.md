# Class `WindowStates`

The xdg_toplevel states a window's app is told about, read from [`window.states`](./Window#states).

States are hints to the app about how it is shown. They don't move or resize the window: a config that maximizes a window sets `"maximized"` and also moves and sizes it. Changes reach the app with the next configure, which Hazel sends at the end of the current turn of its event loop, so several changes in one handler go out together.

```lua
local function show_as_tiled(window)
	window.states:set("maximized", false)
	for _, edge in ipairs({ "tiled_left", "tiled_right", "tiled_top", "tiled_bottom" }) do
		window.states:set(edge, true)
	end
end

show_as_tiled(window)
```

## States

- `maximized`: the app should drop its shadows and rounded corners and fill the size it is given.
- `fullscreen`: the window covers an output, and the app leaves out its own title bar and borders. Hazel draws a window with this state above `top` layers such as bars, and below `overlay` layers.
- `resizing`: an interactive resize is going on. `test/windower.lua` sets it for the length of a drag.
- `activated`: the app draws itself as the active window. The same flag as [`window.activated`](./Window#activated).
- `tiled_left`, `tiled_right`, `tiled_top`, `tiled_bottom`: that edge touches something, so the app should draw it square and without a shadow.
- `suspended`: the window can't be seen, so the app may stop drawing. Hazel never sets it by itself.

Taskbars see `maximized`, `fullscreen` and `activated` through wlr-foreign-toplevel.

## Methods

### `states:has(name: string) -> boolean` {#has}

Whether the state is set. It reads what Hazel will send or has sent, not what the app has acknowledged. An unknown name gives false.

```lua
local maximized = window.states:has("maximized")
```

### `states:list() -> string[]` {#list}

Every state that is set, as a new table of names.

```lua
print(table.concat(window.states:list(), ", "))
```

### `states:set(name: string, enabled: boolean) -> nil` {#set}

Sets or clears one state. An unknown name is ignored without an error, so check the spelling against the [list above](#states).

```lua
window.states:set("resizing", true)
window.states:set("resizing", false)
```
