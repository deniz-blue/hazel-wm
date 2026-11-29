# List

`WindowList`, `OutputList`, `LayerList`, `SeatList` and `DrawableList` are lists. Each has these three, and its own lookups listed with it.

- `list:get(index: integer) -> T?`: counting from 1; nil out of range
- `list:all() -> T[]`: a new plain table; changing it changes nothing else
- `list:count() -> integer`

A list is not a table: `list[1]`, `#list` and `table.insert(list, x)` are errors.
