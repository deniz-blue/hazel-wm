# Class `Modifiers`

The modifiers held during an input event, as `event.modifiers` on [key](./KeyEvent#modifiers) and pointer events.

Implements: <ReferenceIcon page="Set" /> [`Set<ModifierName>`](./Set), with the names `shift`, `ctrl`, `alt`, `super` and `altgr`.

- On pointer events they come from the keyboard on the pointer's seat.
- Empty when that seat has no keyboard.
- Caps Lock and Num Lock are not modifiers here. They are in [`event.locks`](./LockKeys), so `==` compares only the keys held.

Compare with `==` to match exactly those modifiers, and read one name for "held, whatever else is":

```lua
wm.input:on("pointer_button", function(event)
	if event.modifiers == Modifiers("super", "shift") and event.button == Button.Middle then
		event:prevent_default()
	end
end)
```

## Constructors

### `Modifiers(...: ModifierName) -> Modifiers` {#new}

## Properties

### `modifiers.shift: boolean` <Badge type="info" text="read only" /> {#shift}

### `modifiers.ctrl: boolean` <Badge type="info" text="read only" /> {#ctrl}

### `modifiers.alt: boolean` <Badge type="info" text="read only" /> {#alt}

### `modifiers.super: boolean` <Badge type="info" text="read only" /> {#super}

The Super key, also called the logo or Windows key.

### `modifiers.altgr: boolean` <Badge type="info" text="read only" /> {#altgr}

xkb's ISO_Level3_Shift, which is AltGr on layouts that have it.

## Methods

### `modifiers:has(name: string) -> boolean` {#has}

The same as `modifiers.name`. false for a name that isn't a modifier.

### `modifiers:to_list() -> List<string>` {#to_list}

The modifiers held, in the order `shift`, `ctrl`, `alt`, `super`, `altgr`.

## Operators

### `modifiers == other -> boolean` {#equals}

True when `other` is a [Set](./Set) of the same names.
