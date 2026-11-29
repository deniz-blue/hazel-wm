# Class `WindowList`

Every window Hazel knows about, as [`wm.windows`](./Wm).

Implements: [`List<Window>`](./List)

`all()` and `get()` list the visible windows from the bottom of the stack to the top, then the hidden ones. A window is in the list from the moment the app creates it, before it has content, until it closes.

```lua
for _, window in ipairs(wm.windows:all()) do
	if window.app_id == "foot" then
		window.box.opacity = 0.95
	end
end
```

## Methods

### `wm.windows:under(point: Point) -> Window?` {#under}

The topmost visible window whose input box contains `point`, in global coordinates. It uses the same rules as pointer input: each window's [`input`](./Window#input) box, and its rounded corners cut away unless a popup is there. nil when there is none.

```lua
local hovered = wm.windows:under(pointer:position())
if hovered then hovered:raise() end
```

### `wm.windows:on(event: "new_window", fn: function) -> function` {#on}

Listens for [`new_window`](#new_window), the only event here; the others are on each window. Any other name raises an error. The returned function stops listening.

## Events

Listen with `wm.windows:on(name, fn)`, which returns a function that stops listening.

### `"new_window" (window: Window)` {#new_window}

An app created a window. It has no content yet: `window.size` is nil until [`first_content`](./Window#first_content). Hazel has put it at 0,0 and nothing more, so this is where per-window listeners and settings go.

After a reload it fires once for each window that already exists, so per-window listeners only need adding here. Those windows already have content; a new one does not yet.

```lua
wm.windows:on("new_window", function(window)
	window.decoration = "server"
	window:on("first_content", function(window)
		seat:focus(window)
	end)
end)
```
