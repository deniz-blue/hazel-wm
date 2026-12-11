# Class `WindowBlurRequest`

What a [`blur_request`](./Window#blur_request) carries: the app asking for blur behind part of itself.

- Unless a handler calls [`request:prevent_default()`](#prevent_default), Hazel blurs behind the region the app asked for, by [`box.blur_radius`](./WindowBox#blur_radius) or else [`wm.blur_radius`](./Wm#blur_radius).
- A refused region stays refused until the app asks again.

```lua
window:on("blur_request", function(request, window)
	if not window.app_id:find("^org.gnome") then request:prevent_default() end
end)
```

## Properties

### `request.window: Window` <Badge type="info" text="read only" /> {#window}

The window that asked. The same one the handler gets last.

## Methods

### `request:prevent_default() -> nil` {#prevent_default}

Keeps Hazel from blurring behind the region this request asks for. [`box.blur_behind`](./WindowBox#blur_behind) still blurs the whole window when set.
