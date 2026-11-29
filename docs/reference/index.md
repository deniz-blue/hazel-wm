# Lua API reference

The config's `main.lua` runs with these [globals](./globals); everything else is reached from `wm`. Each type has its own page, listed in the sidebar.

Notation: `Type?` is `Type` or `nil`. `a|b` is a string that is one of the listed values. Indexes are 1-based. Coordinates are logical pixels. `Window`, `Layer` and `Output` compare with `==`. Every `:on(event, fn)` returns a function that removes `fn` again.

Reading or setting a field that a Hazel object does not have raises an error naming the type and the field, for example `Output has no field "colour"`. Setting a field that can only be read raises `Window.id is read-only`. `Key` and `Button` raise for names they do not know.

`hazel --dump-typedefs` prints LuaLS type definitions for the whole API; the repository keeps them in `lua/types.lua`.
