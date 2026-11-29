# WindowList

A List of Window: `all()` is the bottom of the stack first, then hidden windows.

- `wm.windows:under(point: Point) -> Window?`
- `wm.windows:on("new_window", function(window: Window) end)`: the only event here; the others are on each window. After a reload it fires once for each window that already exists, so per-window listeners only need adding here. Those windows already have content; a new one does not yet
