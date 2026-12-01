# Interface `Set<T>`

A set of names or values, such as the modifiers held during a key press.

Implemented by [`Modifiers`](./Modifiers), [`LockKeys`](./LockKeys), [`InputCapabilities`](./InputCapabilities), [`WindowStates`](./WindowStates), [`KeysymSet`](./KeysymSet) and [`MouseButtonSet`](./MouseButtonSet). [`Set(...)`](./globals#set) makes a plain one of strings.

- `set.name` is true or false: `event.modifiers.super`, `keyboard.pressed.Escape`.
- Two sets are `==` when they hold the same things by name, whatever kind of set each one is and whatever order they were given in.

```lua
wm.input:on("key", function(event)
	if event.state == "pressed" and event.raw_key == Key.l and event.modifiers == Modifiers("super", "shift") then
		Process.spawn("swaylock")
	end
end)
```

## Methods

### `set:has(value: T) -> boolean` {#has}

Whether the set holds `value`. For a set of names, the same as `set.name`.

- false for a value this kind of set never holds.

### `set:list() -> T[]` {#list}

Everything held, as a new plain table.

- Changing the table changes nothing else.

## Operators

### `set == other -> boolean` {#equals}

True when both hold the same names. `Modifiers("super") == Set("super")` is true.
