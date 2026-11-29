# Globals

- `wm: Wm`
- `Key: table<string, Keysym>`
- `Button: table<string, MouseButton>`
- `Point(x: number, y: number) -> Point`
- `Point(point: Point | table) -> Point`
- `Rect(x: number, y: number, width: number, height: number) -> Rect`: each value rounds to the nearest whole pixel
- `Rect(position: Point, size: Size) -> Rect`: rounded the same way
- `Rect(rect: Rect | table) -> Rect`
- `Anim: table`: makes [animated values](./Animated)
- `Timer: table`: [timers](./Timer)
- `Process: table`: [starting and signalling processes](./Process)
- `Text: table`: [measuring text](./Text)
- `Drawable: table`: [making drawables](./Drawable)
