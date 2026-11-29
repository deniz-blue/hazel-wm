# Input

- `wm.input.seats: SeatList`
- `wm.input:target_under(point: Point) -> Window|Layer|nil`

## Input events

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
