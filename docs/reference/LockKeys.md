# Class `LockKeys`

Which lock keys are on during an input event, as `event.locks` on [key](./KeyEvent#locks) and pointer events.

Implements: <ReferenceIcon page="Set" /> [`Set<LockKeyName>`](./Set), with the names `caps_lock` and `num_lock`.

- A lock is on after its key is pressed once and off after the next press, whether or not the key is held.
- On pointer events they come from the keyboard on the pointer's seat. Empty when that seat has no keyboard.

```lua
wm.input:on("key", function(event)
	if event.state == "released" and event.raw_key == Key.Caps_Lock then
		print(event.locks.caps_lock and "Caps Lock on" or "Caps Lock off")
	end
end)
```

## Properties

### `locks.caps_lock: boolean` <Badge type="info" text="read only" /> {#caps_lock}

### `locks.num_lock: boolean` <Badge type="info" text="read only" /> {#num_lock}

## Methods

### `locks:has(name: string) -> boolean` {#has}

The same as `locks.name`. false for any other name.

### `locks:to_list() -> List<string>` {#to_list}

The locks that are on, in the order `caps_lock`, `num_lock`.

## Operators

### `locks == other -> boolean` {#equals}

True when `other` is a [Set](./Set) of the same names.
