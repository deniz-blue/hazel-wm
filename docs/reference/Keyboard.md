# Keyboard

- `keyboard:seat() -> Seat?`
- `keyboard:key(evdev_code: integer, state: "pressed"|"released") -> nil`: linux `input-event-codes.h` value, 30 is A
- `keyboard.layout: string`: settable to an xkb layout name; one that xkb cannot load raises and leaves the layout as it was
- `keyboard.repeat_rate: integer`: settable, keys per second, 0 or more; assigning it keeps the delay
- `keyboard.repeat_delay: integer`: settable, milliseconds before repeating starts, 0 or more; assigning it keeps the rate
