# Lua API reference

The config's `main.lua` runs with these [globals](./globals); everything else is reached from `wm`. Each type has its own page, listed in the sidebar.

## Notation

`Type?` is `Type` or `nil`. `"a" | "b"` is a string that is one of the listed values. Indexes are 1-based, and coordinates are logical pixels. `Window`, `Layer` and `Output` compare with `==`.

A member marked <Badge type="info" text="read only" /> can be read but not set.

Event headings show the event's name and what its handler gets, like `"resized" (window: Window)`. Requests are events too: a client asking for something, such as to be maximized, that the config decides whether to do.

## Errors

Reading or setting a field that a Hazel object does not have raises an error naming the type and the field, for example `Output has no field "colour"`. Setting a field that can only be read raises `Window.id is read-only`. `Key` and `Button` raise for names they do not know.

## Type definitions

`hazel --dump-typedefs` prints LuaLS type definitions for the whole API; the repository keeps them in `lua/types.lua`.
