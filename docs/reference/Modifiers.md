# Class `Modifiers`

Which modifiers were on when an input event happened, as `event.modifiers` on [key](./KeyEvent#modifiers) and pointer events.

On pointer events they are the modifiers of the keyboard on the pointer's seat, so super and a mouse button can be told from the button alone:

```lua
wm.input:on("pointer_button", function(event)
	if event.modifiers.super and event.modifiers.shift and event.button == Button.Middle then
		event:prevent_default()
	end
end)
```

## Properties

### `modifiers.shift: boolean` <Badge type="info" text="read only" /> {#shift}

### `modifiers.ctrl: boolean` <Badge type="info" text="read only" /> {#ctrl}

### `modifiers.alt: boolean` <Badge type="info" text="read only" /> {#alt}

### `modifiers.super: boolean` <Badge type="info" text="read only" /> {#super}

The super key, also called the logo or Windows key.

### `modifiers.altgr: boolean` <Badge type="info" text="read only" /> {#altgr}

xkb's ISO_Level3_Shift, which is AltGr on layouts that have it.

### `modifiers.caps_lock: boolean` <Badge type="info" text="read only" /> {#caps_lock}

Whether caps lock is on, not whether its key is held.

### `modifiers.num_lock: boolean` <Badge type="info" text="read only" /> {#num_lock}

Whether num lock is on, not whether its key is held.
