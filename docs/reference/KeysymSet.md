# Class `KeysymSet`

The keys held on a keyboard, from [`keyboard.pressed`](./Keyboard#pressed). A [`Set<Keysym>`](./Set).

Each key is read without modifiers, so Shift and W held give `w` and `Shift_L`.

```lua
local keys = seat.keyboard.pressed
if keys:has(Key.w) and keys.Shift_L then print("Shift+W") end
for _, key in ipairs(keys:to_list()) do print(key) end
```

- `keys.name` is true or false, for any xkb keysym name.
- `keys:has` takes a [`Keysym`](./Keysym) or its name.
- [`keys:to_list()`](./Set#to_list) gives Keysyms, in the order of the keys on the keyboard.

**Errors** reading `keys.name` for a name that is not a keysym.
