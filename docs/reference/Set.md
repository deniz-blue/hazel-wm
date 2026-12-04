# Interface `Set<T>`

A set of names or values, such as the modifiers held during a key press.

- `set.name` is true or false: `event.modifiers.super`, `keyboard.pressed.Escape`.
- Two sets are `==` when they hold the same things by name, whatever kind of set each one is and whatever order they were given in.

Implemented by:

- <ReferenceIcon page="Modifiers" /> [`Modifiers`](./Modifiers)
- <ReferenceIcon page="LockKeys" /> [`LockKeys`](./LockKeys)
- <ReferenceIcon page="InputCapabilities" /> [`InputCapabilities`](./InputCapabilities)
- <ReferenceIcon page="WindowStates" /> [`WindowStates`](./WindowStates)
- <ReferenceIcon page="KeysymSet" /> [`KeysymSet`](./KeysymSet)
- <ReferenceIcon page="MouseButtonSet" /> [`MouseButtonSet`](./MouseButtonSet)

```lua
wm.input:on("key", function(event)
	if event.state == "pressed" and event.raw_key == Key.l and event.modifiers == Modifiers("super", "shift") then
		Process.spawn("swaylock")
	end
end)
```

## Constructors

### `Set(...: string) -> Set<string>` {#new}

A plain set of the names given.

## Methods

### `set:has(value: T) -> boolean` {#has}

Whether the set holds `value`. For a set of names, the same as `set.name`.

- false for a value this kind of set never holds.

### `set:to_list() -> List<T>` {#to_list}

Everything held, in a new [List](./List).

- Changing the List changes nothing else.

## Operators

### `set == other -> boolean` {#equals}

True when both hold the same names. `Modifiers("super") == Set("super")` is true.
