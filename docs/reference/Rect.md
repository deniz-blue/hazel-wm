# Rect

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
