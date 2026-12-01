# Lua API reference

The config's `main.lua` runs with these [globals](./globals). Everything else is reached from `wm`.

## Notation

- `Type?` is `Type` or `nil`.
- `"a" | "b"` is a string that is one of the listed values.
- Indexes start at 1. Coordinates are logical pixels.
- A member marked <Badge type="info" text="read only" /> can be read but not set.

Event headings show the event's name and what its handler gets, like `"resized" (window: Window)`. When the event is on an object, that object comes last. Requests are events too: an app asking for something, such as to be maximized, that the config decides whether to do.

## Comparing

Objects that stand for one thing in the compositor compare with `==`: windows, layers, outputs, seats and drawables, and also keysyms and mouse buttons. A `Point` or `Rect` is only equal to itself, so compare its fields.

## Text

Every Hazel object works with `tostring`, `print` and `..`. Joining with `..` turns both sides into text, so a string or a number can be on either side: `"Pressed: " .. event.keyboard.pressed` gives `"Pressed: {a, Shift_L}"` while a and Shift are held.

| Object | Text |
| --- | --- |
| Sets | their names in braces: `{a, Shift_L}`, `{Left}`, `{}` |
| Lists | kind and count: `WindowList(3)` |
| `Window`, `WindowBox`, `WindowDragRequest`, `ShortcutsInhibitor` | the window's app id and title: `Window(kitty "~")` |
| `Output`, `LockSurface` | the output's name: `Output(eDP-1)` |
| `Layer` | its namespace: `Layer(waybar)` |
| `Seat`, `Keyboard`, `Pointer`, `Cursor`, `SeatClipboard` | the seat's name: `Keyboard(seat0)` |
| `InputDevice` | its name: `InputDevice(AT Translated Set 2 keyboard)` |
| `Timer` | its id: `Timer(3)` |
| `PointerConstraint` | its kind: `PointerConstraint(locked)` |
| `ClipboardOffer` | its mime types: `ClipboardOffer(text/plain, UTF8_STRING)` |
| `SessionLock` | its state: `SessionLock(unlocked)` |
| `KeyEvent`, `PointerButtonEvent` | state and key or button: `KeyEvent(pressed Return)` |
| `PointerMoveEvent` | the position: `PointerMoveEvent(640, 400)` |
| `PointerScrollEvent` | the source: `PointerScrollEvent(wheel)` |
| `PointerGestureEvent` | kind and phase: `PointerGestureEvent(swipe begin)` |
| `Wm`, `Input`, `Key`, `Button` | the name alone |

- An output, input device or pointer constraint that no longer exists shows `gone`: `Output(gone)`.
- Values show what they hold. Their pages give the form, such as [`Color`](./Color#tostring) and [`Size`](./Size#concat).

## Errors

- Reading or setting a field a Hazel object doesn't have raises an error naming the type and the field, for example `Output has no field "colour"`.
- Setting a field that can only be read raises an error like `Window.id is read-only`.
- `Key` and `Button` raise an error for names they don't know.

## Type definitions

`hazel typedefs` prints LuaLS type definitions for the whole API. The repository keeps them in `lua/types.lua`.
