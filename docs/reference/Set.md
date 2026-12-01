# Interface `Set<T>`

A set of names, such as the modifiers held during a key press.

Implemented by [`Modifiers`](./Modifiers), [`LockKeys`](./LockKeys), [`InputCapabilities`](./InputCapabilities) and [`WindowStates`](./WindowStates). [`Set(...)`](./globals#set) makes a plain one.

- `set.name` is true or false: `event.modifiers.super`.
- Two sets are `==` when they hold the same names, whatever kind of set each one is and whatever order the names were given in.

```lua
wm.input:on("key", function(event)
	if event.state == "Pressed" and event.raw_key == Key.l and event.modifiers == Modifiers("super", "shift") then
		Process.spawn("swaylock")
	end
end)
```

## Methods

### `set:has(name: string) -> boolean` {#has}

Whether the set holds `name`. The same as `set.name`.

- false for a name this kind of set never holds.

### `set:list() -> string[]` {#list}

Every name held, as a new plain table.

- Changing the table changes nothing else.

## Operators

### `set == other -> boolean` {#equals}

True when both hold the same names. `Modifiers("super") == Set("super")` is true.
