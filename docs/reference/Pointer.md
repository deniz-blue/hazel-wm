# Pointer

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
