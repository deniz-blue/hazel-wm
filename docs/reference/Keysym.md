# Enum `Keysym`

An xkb keysym, the symbol a key produces, taken from the `Key` table or from a [KeyEvent](./KeyEvent).

```lua
local quit_key = Key.Escape
local name = tostring(quit_key)
local same = Key.escape == quit_key
```

## Values

### `Key.<name> -> Keysym` {#key}

The keysym with this xkb name, such as `Key.Return`, `Key.a`, `Key.F1`, `Key.KP_Add` or `Key.XF86AudioRaiseVolume`. An unknown name raises an error.

Names are matched without regard to case, and when that matches two keysyms the lowercase one wins: `Key.A` is `a`, and `Key.f1` is `F1`. To match a shifted letter, compare `event.raw_key` with the lowercase key and check `event.modifiers.shift`.

## Operators

### `keysym == keysym -> boolean` {#equals}

True when both are the same keysym.

Lua only compares two userdata this way, so `keysym == "a"` and `keysym == 97` are always false. Compare names with `tostring(keysym) == "a"`.

### `tostring(keysym) -> string` {#tostring}

The xkb name, such as `"Return"` or `"A"`.

### `keysym .. value -> string` {#concat}

Joins the name with a string or another keysym, on either side: `"key " .. Key.Return` is `"key Return"`.
