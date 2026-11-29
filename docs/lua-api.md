# Lua API

Notation: `Type?` is `Type` or `nil`. `a|b` is a string that is one of the listed values. Indexes are 1-based. Coordinates are logical pixels. `Window`, `Layer` and `Output` compare with `==`. Every `:on(event, fn)` returns a function that removes `fn` again.

Reading or setting a field that a Hazel object does not have raises an error naming the type and the field, for example `Output has no field "colour"`. Setting a field that can only be read raises `Window.id is read-only`. `Key` and `Button` raise for names they do not know.

## Globals

- `wm: Wm`
- `Key: table<string, Keysym>`
- `Button: table<string, MouseButton>`
- `Point(x: number, y: number) -> Point`
- `Point(point: Point | table) -> Point`
- `Rect(x: number, y: number, width: number, height: number) -> Rect`: each value rounds to the nearest whole pixel
- `Rect(rect: Rect | table) -> Rect`
- `Anim: table`: the animated values below
- `Timer: table`: timers, below
- `Process: table`: starting and signalling processes, below
- `Text: table`: measuring text, below
- `Drawable: table`: making drawables, below

## List

`WindowList`, `OutputList`, `LayerList`, `SeatList` and `DrawableList` are lists. Each has these three, and its own lookups listed with it.

- `list:get(index: integer) -> T?`: counting from 1; nil out of range
- `list:all() -> T[]`: a new plain table; changing it changes nothing else
- `list:count() -> integer`

A list is not a table: `list[1]`, `#list` and `table.insert(list, x)` are errors.

## Point

- `point.x: number`
- `point.y: number`
- `point:add(other: Point) -> nil`: adds in place
- `point + other -> Point`
- `point - other -> Point`
- `point * other -> Point`: per component
- `point * number -> Point`, `number * point -> Point`

## Size

- `size.width: number`
- `size.height: number`
- a negative or NaN width or height raises an error

## Rect

- `rect.x: number`
- `rect.y: number`
- `rect.width: number`
- `rect.height: number`
- a negative size, or an edge outside the 32-bit range, raises an error
- `rect:contains(point: Point) -> boolean`: the left and top edges are inside, the right and bottom ones are not
- `rect:intersects(other: Rect) -> boolean`
- `rect:intersection(other: Rect) -> Rect?`
- `rect:merge(other: Rect) -> Rect`: smallest rect containing both; raises if the result is outside the 32-bit range
- `rect:inset(top: number, right: number, bottom: number, left: number) -> Rect`: moves each side inwards by its amount; a negative amount moves it outwards. The size never goes below 0x0
- `rect:inset(amount: number) -> Rect`: the same amount on every side
- `rect:center() -> Point`: can be halfway between pixels
- `rect:constrain(point: Point) -> Point`: the nearest point inside the rect. A point already inside comes back unchanged; one past the right or bottom edge lands on the last pixel inside, so `rect:contains` is true for the result
- `rect:constrain(other: Rect) -> Rect`: `other` moved the least distance that puts it inside the rect, and first shrunk to the rect's size on any axis where it is bigger
- `rect:split(axis: "horizontal"|"vertical", ratio: number, gap: number?) -> Rect, Rect`: two parts with `gap` (default 0) between them. `"horizontal"` puts them side by side, `"vertical"` one above the other. The first part gets `ratio` (0 to 1) of the room left after the gap, rounded to a whole pixel, and the second the rest
- `rect + point -> Rect`, `point + rect -> Rect`: moved by the point, rounded to whole pixels
- `rect * number -> Rect`, `number * rect -> Rect`: position and size scaled. Each edge is scaled and rounded on its own, so rects that touched still touch

## Animated values

Window properties take a plain value or an animated one. A plain value is one that never moves. Values are numbers, Points, Sizes, Rects and colours (`"#rrggbb"` or `"#rrggbbaa"`); a table with `x` and `y` is a Point, one with `width` and `height` a Size, one with all four a Rect. Colours blend in OKLab.

An animation gets its start when it is first assigned to a property: the property's drawn value at that moment, and for a spring also the speed the property was moving at, so an interrupted animation carries on smoothly. Assigning the same value to a second property shares its motion. Inside `Anim.mix`, `a` and `b` start from the property too, and an animated `t` starts from 0. Before it is assigned, a value reads as its target.

The compositor samples every value once per output frame, from the frame clock. `now()` and `settled()` read the same clock, so they give the same answer through a whole frame.

- `Anim.spring(to, options: { stiffness: number?, damping_ratio: number? }?) -> Animated`: `stiffness` defaults to 400, `damping_ratio` to 1 (no overshoot; below 1 bounces). Both above 0. `to` is plain
- `Anim.tween(to, ms: number, easing: "linear"|"ease_in"|"ease_out"|"ease_in_out"?) -> Animated`: `easing` defaults to `"ease_out"`. `to` is plain
- `Anim.throttle(value, ms: number) -> Animated`: `value` held, changing at most every `ms`, and once more when it settles
- `Anim.delay(value, ms: number) -> Animated`: `value` holds still for `ms` after it is assigned, then starts
- `Anim.mix(a, b, t) -> Animated`: `a` blended toward `b` by `t`, a number that is not clamped. `a` and `b` are the same kind
- `animated:now() -> value`: sampled at the current frame
- `animated:target() -> value`: where it ends; for a mix, the mix of the targets
- `animated:settled() -> boolean`
- arithmetic on animated values (`+`, `*`) is not there

## Wm

- `wm.name: string`
- `wm.input: Input`
- `wm.session_lock: SessionLock`
- `wm.windows: WindowList`
- `wm.layers: LayerList`
- `wm.outputs: OutputList`
- `wm.is_reload: boolean`
- `wm.wayland_display: string`
- `wm.is_session_locked: boolean`
- `wm.store: table`: survives reloads, holds booleans, numbers, strings, Points, Sizes, Rects and tables of those
- `wm.instruction_budget: integer`: how many Lua instructions one call from Hazel into Lua may run, default 500000, at least 1000. See Instruction budget below
- `wm:screenshot(path: string, output: Output?, options: { cursor: boolean? }?) -> nil`: writes a PNG of `output`, or of the main output when it is left out. A virtual output can be shot too. The cursors are left out unless `cursor = true`
- `wm:import_environment(variables: table) -> string[]`: pushes variables to systemd and dbus, returns the errors
- `wm:reload() -> nil`
- `wm:quit() -> nil`

### Wm events

- `wm:on("ready", function() end)`
- `wm:on("unload", function() end)`
- `wm:on("session_locked", function() end)`
- `wm:on("session_unlocked", function() end)`
- `wm:on("tick", function() end)`
- `wm:on("overrun", function(info: OverrunInfo) end)`: a call into Lua ran over `wm.instruction_budget` and was stopped. `info.source` is `"config"`, `"timer"`, `"socket"`, `"process"`, `"clipboard"` or the name of the event whose handler it was; `info.traceback` is where it was stopped; `info.instructions` is how many it ran, counted in steps of 1000

## Instruction budget

Every call Hazel makes into Lua has a budget of `wm.instruction_budget` instructions: loading the config, each event handler, each timer callback, each `Process` and clipboard callback, and each chunk from the socket. A call that runs over is stopped with an error, which is logged, or for a socket chunk sent back. Nothing is unregistered: the handler or timer runs again next time. Then `overrun` fires, once, with its own budget; an `overrun` handler that runs over does not fire `overrun` again. A config load that runs over fails like any other load error, and the previous config stays.

The default stops `while true do end` in about 3 ms and leaves room for handlers far heavier than layout code: building and sorting 2000 small tables takes about 160000 instructions. Calls made while another call is running, such as a handler for an event that Lua's own assignment caused, share the outer call's budget. `pcall`, `xpcall` and coroutines cannot catch running over: the error passes through them. Time spent inside Hazel's own functions is not counted, only Lua instructions.

## Socket

Hazel runs Lua chunks sent to the Unix socket `$XDG_RUNTIME_DIR/hazel-$WAYLAND_DISPLAY.sock` (mode 0600) in the config's Lua state, one chunk per connection: the client writes the chunk, shuts down its sending side and reads the reply. The reply is `ok` or `error` on its own line, then the returned values separated by tabs, or the error with its traceback. A chunk is tried as `return <chunk>` first, so `wm.windows:count()` returns its value, as in the `lua` prompt. Strings come back as they are, plain tables are shown with their contents (three levels deep, 50 items each), and anything else goes through `tostring`.

- `hazel eval '<lua>'`: sends the chunk, or standard input when there is no argument, prints the reply and exits 0, 1 on a Lua error, 2 when Hazel cannot be reached
- `hazel repl`: one chunk per line, waiting for more lines while a chunk is unfinished, as in the `lua` prompt

## Timer

- `Timer.after(delay_ms: number, callback: function) -> Timer`
- `Timer.every(interval_ms: number, callback: function) -> Timer`
- `Timer.now() -> integer`: milliseconds since the compositor started
- `timer:cancel() -> boolean`

## Process

- `Process.spawn(program: string, args: string[]?, options: ProcessOptions?) -> integer`: starts the process without waiting for it and returns its pid. Processes with an `on_*` callback are stopped on reload unless `survives_reload` is set
- `Process.kill(pid: integer, signal: "term"|"kill"|"int"|"hup"?) -> boolean`: signals a process started with `Process.spawn`; false when there is no such process. `signal` defaults to `"term"`
- `ProcessOptions.env: table<string, string>?`
- `ProcessOptions.cwd: string?`
- `ProcessOptions.timeout: number?`: milliseconds before SIGTERM, SIGKILL a second later
- `ProcessOptions.on_stdout: fun(line: string)?`
- `ProcessOptions.on_stderr: fun(line: string)?`
- `ProcessOptions.on_exit: fun(report: ExitReport)?`
- `ProcessOptions.survives_reload: boolean?`: keep running through a reload, callbacks dropped
- `ExitReport.status: integer?`: nil when killed by a signal
- `ExitReport.signal: integer?`
- `ExitReport.timed_out: boolean`

## WindowList

A List of Window: `all()` is the bottom of the stack first, then hidden windows.

- `wm.windows:under(point: Point) -> Window?`
- `wm.windows:on("new_window", function(window: Window) end)`: the only event here; the others are on each window. After a reload it fires once for each window that already exists, so per-window listeners only need adding here. Those windows already have content; a new one does not yet

## Window

Properties are read and assigned as fields. Only `close`, `raise`, `request_size` and `on` are methods.

- `window.box: WindowBox`: the drawn geometry, below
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

## WindowBox

Each field but `visible` takes a plain value or an Animated, and reads back as an Animated: the one assigned, or a settled one for a plain value. `:now()` is what is on screen this frame, `:target()` where it is going.

- `box.position: Point|Animated`: assigning moves the window itself to the target at once, and the drawn box follows as the value animates. Where the window itself is decides which outputs it is on, and is the box `window.input = "target"` uses. Unassigned, it reads as where the window is
- `box.size: Size|Animated|nil`: the box the window is drawn in; the buffer is scaled to it. nil (the default) follows the size the app has committed, and reads back as that size
- `box.opacity: number|Animated`: 0 to 1, default 1. Also applies to the window's drawables
- `box.corner_radius: number|Animated|(number|Animated)[]|nil`: rounds the corners of the drawn box, in logical pixels, like CSS `border-radius`. One value rounds every corner; four are top-left, top-right, bottom-right, bottom-left. Each is limited to half the shorter side. Reads back as one Animated when every corner got the same value, otherwise a table of four, and nil when unset. The client surface and its subsurfaces are cut to the rounded box, antialiased, and the cut follows the drawn box while it animates and while the window closes. The cut-away corners take no pointer input: clicks and hover there reach whatever is under the window, unless one of its popups is there. Input follows `window.input`, rounded the same way. Popups and drawables are not cut; a border drawable matches with `radius = window radius + border width`. Where two antialiased edges meet on the same curve, the background shows through a little, so a border in front of the window meets it without a seam when it reaches a pixel over the window's edge (`border_width = width + 1`). nil or 0 leaves the window square, which is the default
- `box.visible: boolean`: a plain boolean, not animated; default true. false takes the window off the screen: it is not drawn, takes no input, seats whose keyboard focus is on it lose it, it gets no frame callbacks unless a window drawable shows it (see Drawable), and wlr-foreign-toplevel reports it minimized. It stays in `wm.windows`, after the visible ones

### Window events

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

## WindowStates

State names: `maximized`, `fullscreen`, `resizing`, `activated`, `tiled_left`, `tiled_right`, `tiled_top`, `tiled_bottom`, `suspended`.

- `states:has(name: string) -> boolean`
- `states:list() -> string[]`
- `states:set(name: string, enabled: boolean) -> nil`

## WindowDragRequest

- `request.window: Window`
- `request.pointer: Pointer`
- `request.edges: string?`: `top`, `bottom`, `left`, `right`, `top_left`, `top_right`, `bottom_left`, `bottom_right`, `none`; nil for a move

## LayerList

A List of Layer.

- `wm.layers:namespace(name: string) -> Layer[]`
- `wm.layers:depth(depth: "background"|"bottom"|"top"|"overlay") -> Layer[]`: any other depth is an error
- `wm.layers:on_output(name: string) -> Layer[]`
- `wm.layers:under(point: Point) -> Layer?`

### LayerList events

- `wm.layers:on("new_layer", function(layer: Layer) end)`: the only event here; the others are on each layer. After a reload it fires once for each layer that already exists, so per-layer listeners only need adding here

## Layer

Fields are read only. Only `close` and `on` are methods.

- `layer.kind: "layer"`
- `layer.namespace: string`
- `layer.depth: "background"|"bottom"|"top"|"overlay"`
- `layer.position: Point`
- `layer.size: Size`
- `layer.output: Output?`: the output the layer was created on, also after it is closed; nil once that output is gone
- `layer.keyboard_interactivity: "none"|"exclusive"|"on_demand"`
- `layer.anchor: { top: boolean, bottom: boolean, left: boolean, right: boolean }`
- `layer.margin: { top: integer, right: integer, bottom: integer, left: integer }`
- `layer.exclusive_zone: integer`: the protocol value: above 0 reserves that many pixels, 0 moves out of the way of reserving layers, -1 ignores them
- `layer.exclusive_edge: "top"|"bottom"|"left"|"right"|nil`: only what the client set with `set_exclusive_edge`; nil when it did not. Without it the zone applies to the edge the anchors imply: the single anchored edge, or the one opposite the missing edge when three are anchored; none with zero, two or four anchors
- `layer.requested_size: Size`: what the client asked for; 0 in a dimension means stretch between the anchors. `size` is what the layer got after arrangement
- `layer.has_content: boolean`: the layer has committed a buffer
- `layer:close() -> nil`
- `layer:on(event: string, fn: function) -> function`: the events below; the returned function stops listening

### Layer events

Every handler gets the layer.

- `layer:on("first_content", function(layer: Layer) end)`: the first buffer arrived
- `layer:on("changed", function(layer: Layer) end)`: the layer's anchor, exclusive zone, exclusive edge, margin, requested size, keyboard interactivity, depth, `position` or `size` differs from what Lua last saw (from `first_content` or the previous `changed`). One event for all of them; compare the fields yourself to see which. Fires after the layers are arranged, so `position`, `size` and `output:usable_area()` are already the new ones. A layer that another layer or an output change moved gets one too. `size` is the size of the buffer the client last committed, so a change that resizes the layer usually fires twice: once when the compositor applies it, once when the client draws at the new size
- `layer:on("closed", function(layer: Layer) end)`: the layer is already gone from `wm.layers` and from `output:usable_area()`. `layer.output` still answers; `position` and `size` are 0. Its listeners go after this event

Placement stays in Rust: smithay arranges the layers, and `position`, `size` and `output:usable_area()` are its result. The properties above are the inputs.

## SessionLock

While the session is locked or locking, Rust draws only the lock surfaces on a backdrop, sends pointer and keyboard focus to the lock client and ignores `seat:focus`. Every input event still reaches Lua first; `prevent_default()` keeps one from the lock client.

- `wm.session_lock:state() -> "unlocked"|"locking"|"locked"`
- `wm.session_lock:surfaces() -> LockSurface[]`
- `wm.session_lock:set_backdrop_color(color: string) -> nil`: `#rrggbb` or `#rrggbbaa`, black until set

## LockSurface

- `surface:output() -> Output`
- `surface:has_buffer() -> boolean`

## ShortcutsInhibitor

- `inhibitor:activate() -> nil`
- `inhibitor:deactivate() -> nil`
- `inhibitor:is_active() -> boolean`
- `inhibitor:window() -> Window?`

## SeatClipboard

`seat.clipboard`: the seat's CLIPBOARD selection, whoever owns it. Primary selection is not exposed.

- `seat.clipboard:current() -> ClipboardOffer?`
- `seat.clipboard:set(contents: table) -> nil`: the compositor owns this seat's clipboard with these contents, `{ [mime_type] = data }` with Lua strings as data. An empty table clears it

### SeatClipboard events

- `seat.clipboard:on("changed", function(offer: ClipboardOffer?) end)`: a new owner on that seat, or `nil` when its selection was cleared. Fires from the main loop, never inside a protocol request; `set` from the handler is fine. A `set` from Lua fires it too, with origin `"lua"`

## ClipboardOffer

- `offer.origin: "wayland"|"lua"`
- `offer.seat: Seat?`: nil when the seat is gone
- `offer:mime_types() -> string[]`
- `offer:is_current() -> boolean`
- `offer:read(mime_type: string, max_bytes: integer, callback: function(data: string?, err: string?)) -> nil`: always answers later, from the main loop. `err` is set when the type is not offered, the data is over `max_bytes`, or the clipboard changed before the data arrived

## OutputList

`pairs(wm.outputs)` yields `name, output`.

A List of Output.

- `wm.outputs:name(name: string) -> Output?`
- `wm.outputs:under(point: Point) -> Output[]`
- `wm.outputs:add_virtual(name: string, size: Size) -> Output`: only under the nested (winit) backend; an output with no monitor behind it, placed right of the others and drawn by the same renderer. `size` is 1x1 to 16384x16384 and the name must be new. It can be shot with `wm:screenshot(path, output)`. The tty backend raises

### OutputList events

- `wm.outputs:on("added", function(output: Output) end)`
- `wm.outputs:on("changed", function(output: Output) end)`
- `wm.outputs:on("removed", function(output: Output) end)`: runs before the output is taken away, so its windows and `area` can still be asked about. Only virtual outputs are removed today: the tty backend does not handle unplugging

## Output

- `output.name: string`
- `output.description: string`
- `output.properties: table`: `make`, `model`, `size`, `subpixel`
- `output.mode: OutputMode`: assigning one of `output:modes()` switches to it
- `output:modes() -> OutputMode[]`
- `output.transform: "normal"|"90"|"180"|"270"|"flipped"|"flipped_90"|"flipped_180"|"flipped_270"`: settable
- `output.position: Point`: settable; setting it fires `changed`
- `output.scale: number`: settable, 0.25 to 8
- `output:size() -> Size`: current mode, in physical pixels
- `output:area() -> Rect`: in the global layout
- `output:usable_area() -> Rect`: shortcut for `area` minus the exclusive zones of the layers on this output. It is what you get from `wm.layers:on_output(name)` by subtracting each layer's `exclusive_zone` plus the margin on its exclusive edge
- `output.drawables: DrawableList`: drawables drawn on this output and anchored to its box (`output:area()`, not the usable area). They go when the output does
- `output:remove() -> nil`: removes a virtual output; any other output raises

## OutputMode

- `mode.size: Size`: physical pixels
- `mode.refresh: number`: millihertz
- `mode.current: boolean`
- `mode.preferred: boolean`

## Text

- `Text.measure(text: string, font: Font, max_width: number?, options: { wrap: boolean? }?) -> TextMetrics`: lays `text` out the way a text drawable would, at scale 1, without drawing. Line breaks and tabs count as spaces, and text past 2048 characters is cut. With `max_width` the text is cut with an ellipsis ("…") until it fits, or with `wrap = true` broken into lines no wider than `max_width`: between words where it can, inside a word that is wider than `max_width` on its own

## TextMetrics

- `metrics.width: number`
- `metrics.height: number`: every line, when the text wraps
- `metrics.baseline: number`: from the top to the first line's baseline
- `metrics.text: string`: what would be drawn, with a line break (`"\n"`) where wrapped text breaks

## Font

A table. Fields left out take the default.

- `family: string?`: a font family name, or `"sans-serif"`, `"serif"` or `"monospace"`. The default is `"sans-serif"`. Characters the family does not have come from other installed fonts
- `file: string?`: the path of a font file; used instead of `family`. A path that is not a font is an error when the text is drawn, and nothing is drawn
- `size: number?`: above 0, at most 1024, the default is 14. In logical pixels
- `weight: integer?`: 1 to 1000, the default is 400

## Drawable

A drawable is a value: a rectangle, a line of text, a PNG image or a picture of a window. Making one draws nothing. It is drawn in every DrawableList it is in, placed relative to that list's window, output or the desktop, so the same value can be drawn in several places. Setting a field changes it wherever it is drawn.

- `Drawable.rect(spec: table?) -> Drawable`
- `Drawable.text(spec: table?) -> Drawable`
- `Drawable.image(spec: table) -> Drawable`: `spec.path` is required
- `Drawable.window(spec: table) -> Drawable`: `spec.window` is required

`spec` sets fields by name, as if each were assigned. A field that does not exist, or that belongs to the other kind, is an error, and so is `kind`. Colours are `"#rrggbb"` or `"#rrggbbaa"`.

Fields marked Animated take a plain value or an Animated one (`Anim.spring`, `Anim.tween` and the rest), and read back as an Animated, the same as `window.box`. A new Animated starts from where the field is drawn now, with its current speed. Animated offsets and sizes are drawn rounded to whole logical pixels, and colours move through OKLab. The other fields take and give plain values.

- `drawable.kind: "rect"|"text"|"image"|"window"`: read-only
- `left`, `right`, `width`: Animated integers, nil when unset. Where the drawable is across its parent, the way CSS absolute positioning does it. `left` and `right` are distances in from the parent's edges, negative goes outside it. Any two of the three: both edges stretch the drawable between them, an edge and a width pin that side, a width alone sits at the left edge, and an edge alone takes the drawable's own width (0 for a rect, the PNG's width for an image). Setting the third while two are set is an error; set one to nil first. Offsets are -16384 to 16384, widths 0 to 16384
- `top`, `bottom`, `height`: the same down the parent
- `z: integer`: higher is in front, default 0. Equal z keeps list order, later in front
- `layer: "background"|"bottom"|"top"|"overlay"|nil`: only used in an output's list, where nil means `"top"`. Front to back the order is: overlay, fullscreen windows, top, other windows, bottom, background. Within one name, layer-shell surfaces are in front of drawables
- `visible: boolean`: default true
- rect: `fill` (Animated colour, nil for none), `radius` (Animated integer, clamped to half the shorter side), `border_width` (Animated integer, drawn inside the rectangle), `border_color` (Animated colour)
- text: `text: string`, `font: Font` (setting it replaces the whole font; it reads back as a table), `color` (Animated colour, default white), `max_width: integer?` (longer text is cut with an ellipsis), `wrap: boolean` (default false; with `max_width`, longer text breaks into lines as `Text.measure` with `wrap` does, instead of being cut), `align: "left"|"center"|"right"` (default `"left"`). `width`, or both `left` and `right`, gives the text a box, and `align` places the text in it, and wrapped lines against each other; text wider than its box spills out of it, so set `max_width` to cut or wrap it. No `height`, and `top` or `bottom` but not both
- image: `path: string` (a PNG file; a relative path is from the config directory), `fit: "stretch"|"contain"|"cover"` (default `"stretch"`). The box is set by the anchors like a rect's, and without a width or height the image keeps its own size in pixels on that axis. `"stretch"` fills the box with the whole image, `"contain"` shows the whole image as large as fits, centred, and `"cover"` fills the box and crops the image's centre to it. Setting `path` reads the file then and there: a file that is missing or is not a readable PNG is an error naming the path, and the drawable keeps its old image. Each path is decoded once and shared by every image drawable that uses it until the next reload, which reads files again
- window: `window: Window?`, `popups: boolean` (default false), `fit` (as on an image, default `"stretch"`). A copy of the window's surface and its subsurfaces, scaled into the box, with the popups on top when `popups` is true. Without a width or height the box takes the window's own size on that axis. The copy is only drawn: it takes no pointer or keyboard input, and the window itself is drawn as usual unless its `box.visible` is false. A window that is only shown through a visible window drawable in a drawn list still gets frame callbacks, so a hidden window's picture keeps updating. When the window closes, `window` reads nil and the drawable keeps showing the last frame. That frame is let go when the drawable is in no list any more or `window` is set again

The parent's box is read every frame, so a drawable anchored to a window that springs follows it on its own. Drawables are drawn into pixels at the output's scale, so they stay sharp at fractional scales. A rect's corners are drawn once and its sides and middle are solid colour, so a rect that changes size draws nothing new until its radius, border or colours change. Text is laid out again only when one of its own fields changes, which an animating colour does every frame. An image is uploaded once per list it is in and scaled when drawn, so it is not redrawn as its box moves or resizes.

## DrawableList

`wm.drawables`, `window.drawables`, `output.drawables` and `cursor.drawables` are DrawableLists, Lists of Drawable. They differ in what their drawables are placed against.

- `drawables:add(drawable: Drawable) -> nil`: adds it at the end; adding one that is already in this list is an error
- `drawables:remove(drawable: Drawable) -> boolean`: true when it was in the list
- `drawables:clear() -> nil`
- `window.drawables = { a, b }`: assigning a table (or another DrawableList) replaces the contents, in that order. A drawable listed twice is an error, and nothing changes

`wm.drawables` holds drawables in the global layout, the coordinates windows have. They are placed by `left`, `top`, `width` and `height` only, since the layout has no right or bottom edge, and drawn on every output they overlap. `z` of 0 or more is in front of every window, below 0 behind every window; both are between the `bottom` and `top` layers, and fullscreen windows cover them.

A cursor's list is placed against the pointer's hotspot, a box of size 0, so `left` and `top` are offsets from it. It is drawn on every output the drawables reach, in front of everything including the cursor image.

A window's list goes when the window does, after its close animation; an output's goes with the output. A reload empties every list, so the new script fills them again; if the new script fails to load, the old lists come back.

## Input

- `wm.input.seats: SeatList`
- `wm.input:target_under(point: Point) -> Window|Layer|nil`

### Input events

- `wm.input:on("key", function(event: KeyEvent) end)`: also while the session is locked or locking, so check `wm.is_session_locked`. `prevent_default()` keeps the key from the focused client or the lock screen
- `wm.input:on("shortcuts_inhibit_request", function(inhibitor: ShortcutsInhibitor) end)`: a client asked to receive the compositor's shortcuts. Nothing is granted unless a handler calls `inhibitor:activate()`
- `wm.input:on("pointer_move", function(event: PointerMoveEvent) end)`
- `wm.input:on("pointer_button", function(event: PointerButtonEvent) end)`: before the client gets it
- `wm.input:on("pointer_button_forwarded", function(event: PointerButtonEvent) end)`: after it was delivered
- `wm.input:on("pointer_scroll", function(event: PointerScrollEvent) end)`: before the client gets it, from a device or from `pointer:scroll`. `prevent_default()` keeps it from the client
- `wm.input:on("pointer_gesture", function(event: PointerGestureEvent) end)`
- `wm.input:on("pointer_constraint", function(constraint: PointerConstraint) end)`
- `wm.input:on("new_keyboard", function(keyboard: Keyboard) end)`
- `wm.input:on("new_pointer", function(pointer: Pointer) end)`

## SeatList

A List of Seat.

- `wm.input.seats:name(name: string) -> Seat?`

## Seat

- `seat.name: string`
- `seat.clipboard: SeatClipboard`
- `seat:pointer() -> Pointer?`
- `seat:keyboard() -> Keyboard?`
- `seat:focused() -> Window|Layer|nil`: what this seat's keyboard is focused on
- `seat:focus(target: Window|Layer|nil) -> nil`: nil clears this seat's keyboard focus. Each seat has its own focus, so several windows can be focused at once; a hidden window cannot be focused

## Pointer

- `pointer.cursor: Cursor`
- `pointer:seat() -> Seat?`
- `pointer:position() -> Point`
- `pointer:buttons() -> integer[]`: pressed button codes
- `pointer:window_under() -> Window?`
- `pointer:move(point: Point) -> nil`
- `pointer:button(button: MouseButton, state: "pressed"|"released") -> nil`
- `pointer:scroll(horizontal: number, vertical: number, source: "wheel"|"finger"|"continuous"?) -> nil`: `source` defaults to `"wheel"`
- `pointer:gesture(kind: "swipe"|"pinch"|"hold", phase: "begin"|"update"|"end", options: table?) -> nil`: options are `fingers`, `delta`, `scale`, `rotation`, `cancelled`
- `pointer:grab() -> nil`: exclusive grab
- `pointer:ungrab() -> nil`
- `pointer:grabbed() -> boolean`

## Cursor

What a pointer shows. Each pointer has its own, and a reload sets every field back to its default; if the new script fails to load, the old settings come back.

- `cursor.shape: CursorShapeName?`: a cursor-shape-v1 name such as `"default"`, `"pointer"`, `"text"`, `"move"` or `"nw-resize"`, or `"none"` to hide it. nil shows what the app under the pointer asked for. Any other name is an error
- `cursor.app_shape: string`: read-only, what the app asked for: a shape name, `"surface"` for a cursor it draws itself, or `"none"`
- `cursor.size: Animated number?`: in logical pixels, drawn at each output's scale. nil uses `XCURSOR_SIZE`, or 24 when that is unset
- `cursor.theme: string?`: an XCursor theme name. nil uses `XCURSOR_THEME`, or `"default"` when that is unset. A shape the theme lacks falls back to its `"default"` image, then to a built-in arrow
- `cursor.drawables: DrawableList`: placed against the hotspot and drawn in front of the shape. `shape = "none"` with drawables makes a cursor made only of drawables
- `cursor:on("app_shape_changed", function(cursor: Cursor) end)`: the app asked for another shape; it also fires when the pointer has not moved

A shape set here replaces the app's, including one the app draws itself. Shapes are read from the theme's files the first time each is shown, and animated XCursor images play.

## Keyboard

- `keyboard:seat() -> Seat?`
- `keyboard:key(evdev_code: integer, state: "pressed"|"released") -> nil`: linux `input-event-codes.h` value, 30 is A
- `keyboard.layout: string`: settable to an xkb layout name; one that xkb cannot load raises and leaves the layout as it was
- `keyboard.repeat_rate: integer`: settable, keys per second, 0 or more; assigning it keeps the delay
- `keyboard.repeat_delay: integer`: settable, milliseconds before repeating starts, 0 or more; assigning it keeps the rate

## KeyEvent

- `event.keyboard: Keyboard`
- `event.state: "Pressed"|"Released"`
- `event.serial: number`
- `event.time: number`
- `event.keycode: number`
- `event.key: Keysym`
- `event.raw_key: Keysym`
- `event.keys: Keysym[]`
- `event.modifiers: Modifiers`
- `event.shortcuts_inhibited: boolean`
- `event:prevent_default() -> nil`

## PointerMoveEvent

- `event.pointer: Pointer`
- `event.position: Point`
- `event.output_position: Point?`
- `event.delta: Point`
- `event.delta_unaccel: Point`
- `event.modifiers: Modifiers`
- `event:prevent_default() -> nil`

## PointerButtonEvent

- `event.pointer: Pointer`
- `event.button: MouseButton`
- `event.state: "Pressed"|"Released"`
- `event.modifiers: Modifiers`
- `event:prevent_default() -> nil`

## PointerScrollEvent

- `event.pointer: Pointer`
- `event.delta: Point`: in the pixels the client gets; a wheel notch is 15
- `event.source: "wheel"|"finger"|"continuous"`: as in `pointer:scroll`. A tilted wheel is `"wheel"`
- `event.modifiers: Modifiers`
- `event:prevent_default() -> nil`

## PointerGestureEvent

- `event.pointer: Pointer`
- `event.kind: "swipe"|"pinch"|"hold"`
- `event.phase: "begin"|"update"|"end"`
- `event.fingers: number`
- `event.delta: Point`
- `event.scale: number`
- `event.rotation: number`
- `event.cancelled: boolean`
- `event.modifiers: Modifiers`
- `event:prevent_default() -> nil`

## PointerConstraint

- `constraint:alive() -> boolean`
- `constraint:kind() -> "locked"|"confined"?`: nil once the client destroyed it
- `constraint:is_active() -> boolean`
- `constraint:activate() -> nil`
- `constraint:deactivate() -> nil`
- `constraint:pointer() -> Pointer`
- `constraint:window() -> Window?`

## Modifiers

- `modifiers.shift: boolean`
- `modifiers.ctrl: boolean`
- `modifiers.alt: boolean`
- `modifiers.super: boolean`
- `modifiers.caps_lock: boolean`
- `modifiers.num_lock: boolean`
- `modifiers.altgr: boolean`

## Keysym

- `Key.<name> -> Keysym`: xkb keysym name, case-insensitive
- `keysym == "name" | integer | Keysym`
- `tostring(keysym) -> string`
- `keysym .. string -> string`

## MouseButton

- `Button.Left`, `Button.Right`, `Button.Middle`, `Button.Back`, `Button.Forward`
- `button == "Left" | integer | MouseButton`
- `tostring(button) -> string`
- `button .. string -> string`
