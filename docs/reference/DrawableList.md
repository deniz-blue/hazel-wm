# DrawableList

`wm.drawables`, `window.drawables`, `output.drawables` and `cursor.drawables` are DrawableLists, Lists of Drawable. They differ in what their drawables are placed against.

- `drawables:add(drawable: Drawable) -> nil`: adds it at the end; adding one that is already in this list is an error
- `drawables:remove(drawable: Drawable) -> boolean`: true when it was in the list
- `drawables:clear() -> nil`
- `window.drawables = { a, b }`: assigning a table (or another DrawableList) replaces the contents, in that order. A drawable listed twice is an error, and nothing changes

`wm.drawables` holds drawables in the global layout, the coordinates windows have. They are placed by `left`, `top`, `width` and `height` only, since the layout has no right or bottom edge, and drawn on every output they overlap. `z` of 0 or more is in front of every window, below 0 behind every window; both are between the `bottom` and `top` layers, and fullscreen windows cover them.

A cursor's list is placed against the pointer's hotspot, a box of size 0, so `left` and `top` are offsets from it. It is drawn on every output the drawables reach, in front of everything including the cursor image.

A window's list goes when the window does, after its close animation; an output's goes with the output. A reload empties every list, so the new script fills them again; if the new script fails to load, the old lists come back.
