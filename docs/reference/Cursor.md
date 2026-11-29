# Cursor

What a pointer shows. Each pointer has its own, and a reload sets every field back to its default; if the new script fails to load, the old settings come back.

- `cursor.shape: CursorShapeName?`: a cursor-shape-v1 name such as `"default"`, `"pointer"`, `"text"`, `"move"` or `"nw-resize"`, or `"none"` to hide it. nil shows what the app under the pointer asked for. Any other name is an error
- `cursor.app_shape: string`: read-only, what the app asked for: a shape name, `"surface"` for a cursor it draws itself, or `"none"`
- `cursor.size: Animated number?`: in logical pixels, drawn at each output's scale. nil uses `XCURSOR_SIZE`, or 24 when that is unset
- `cursor.theme: string?`: an XCursor theme name. nil uses `XCURSOR_THEME`, or `"default"` when that is unset. A shape the theme lacks falls back to its `"default"` image, then to a built-in arrow
- `cursor.drawables: DrawableList`: placed against the hotspot and drawn in front of the shape. `shape = "none"` with drawables makes a cursor made only of drawables
- `cursor:on("app_shape_changed", function(cursor: Cursor) end)`: the app asked for another shape; it also fires when the pointer has not moved

A shape set here replaces the app's, including one the app draws itself. Shapes are read from the theme's files the first time each is shown, and animated XCursor images play.
