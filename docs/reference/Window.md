# Window

Properties are read and assigned as fields. Only `close`, `raise`, `request_size` and `on` are methods.

- `window.box: WindowBox`: the drawn geometry
- `window.size: Size?`, read only: the size the app last committed; nil before it has content
- `window.min_size: Size`, `window.max_size: Size`, read only: the limits the app set (xdg_toplevel `set_min_size` and `set_max_size`). 0 on an axis means no limit
- `window.layer: "below"|"normal"|"above"`
- `window.activated: boolean`
- `window.decoration: "server"|"client"|"none"`
- `window.input: "drawn"|"target"|Rect|Animated|nil`: where the window takes pointer input, and how pointer coordinates map into it: the whole client is mapped onto that box, through its offset and scale. `"drawn"` (the default) is the drawn box, `"target"` is the target of `box.position` and the app's size, a Rect (plain or animated) is a box in global coordinates, nil takes no input. Picks what `wm.windows:under`, `pointer:window_under` and `wm.input:target_under` see too. While a button is held, smithay keeps the offset from the press, so a drag inside a scaled window moves 1:1. A Rect reads back as an Animated
- `window.title: string?`, read only
- `window.app_id: string?`, read only
- `window.kind: "window"`, read only
- `window.id: integer`, read only
- `window.parent: Window?`, read only
- `window.has_content: boolean`, read only: the window has committed a buffer
- `window.focused_seats: Seat[]`, read only: the seats whose keyboard focus is on this window, sorted by name
- `window.states: WindowStates`
- `window.drawables: DrawableList`: drawables drawn with the window and anchored to the box it is drawn in this frame, so a drawable follows animated moves and sizes without being updated. Drawables with `z` of 0 or more are in front of the window and below its popups, drawables below 0 are behind the window. The window's drawables go when the window does, after its close animation
- `window:close() -> nil`
- `window:raise() -> nil`
- `window:request_size(size: Size|Animated|nil) -> nil`: the size the app is told. An animated size is sent each time its rounded value changes, so wrap it in `Anim.throttle` to send fewer configures; the last one goes out when it settles. A new request replaces a running animated one, and nil tells the app no size. The app answers by committing a size, which `window.size` reads; it may pick another one (a terminal rounds to whole cells)
- `window:on(event: string, fn: function) -> function`: the events below; the returned function stops listening

## Window events

Every handler gets the window first.

- `window:on("first_content", function(window: Window) end)`: the first buffer arrived
- `window:on("resized", function(window: Window) end)`: `window.size` differs from the one Lua last saw, whether the app changed it on its own or answered `window:request_size`. Once per change; not for moves, and not with the first content
- `window:on("closed", function(window: Window) end)`: the window is already gone from `wm.windows`. `title` and `app_id` still read their last values. If the handler gives it animations that have not settled when it returns, its last frame stays drawn without input until they settle, right below the window that was above it when it closed (on top when there was none, or that window is gone too). Its drawables stay and are drawn with that last frame; they go when it settles. Without that it disappears at once, drawables too. Its listeners go after this event
- `window:on("focus", function(window: Window, seat: Seat, focused: boolean) end)`: `seat`'s keyboard focus moved onto the window (`focused` true) or off it. Moving from one window to another gives the one it left `false` first
- `window:on("title_changed", function(window: Window) end)`
- `window:on("app_id_changed", function(window: Window) end)`
- `window:on("parent_changed", function(window: Window) end)`
- `window:on("bell", function(window: Window) end)`: a bell without a window is not passed on
- `window:on("move_request", function(window: Window, request: WindowDragRequest) end)`
- `window:on("resize_request", function(window: Window, request: WindowDragRequest) end)`
- `window:on("maximize_request", function(window: Window) end)`
- `window:on("unmaximize_request", function(window: Window) end)`
- `window:on("fullscreen_request", function(window: Window, output: Output?) end)`
- `window:on("unfullscreen_request", function(window: Window) end)`
- `window:on("minimize_request", function(window: Window) end)`
- `window:on("unminimize_request", function(window: Window) end)`
- `window:on("activation_request", function(window: Window, token_age_ms: integer?) end)`: tokens of any age; the handler decides whether an old one counts. A taskbar's request through wlr-foreign-toplevel has no token, and `token_age_ms` is nil
- `window:on("decoration_request", function(window: Window) end)`
