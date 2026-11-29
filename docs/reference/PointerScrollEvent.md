# PointerScrollEvent

- `event.pointer: Pointer`
- `event.delta: Point`: in the pixels the client gets; a wheel notch is 15
- `event.source: "wheel"|"finger"|"continuous"`: as in `pointer:scroll`. A tilted wheel is `"wheel"`
- `event.modifiers: Modifiers`
- `event:prevent_default() -> nil`
