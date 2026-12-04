# Interface `DataOwner`

An object with a `data` table that survives reloads.

Implemented by:

- <ReferenceIcon page="Wm" /> [`Wm`](./Wm)
- <ReferenceIcon page="Window" /> [`Window`](./Window)
- <ReferenceIcon page="Output" /> [`Output`](./Output)
- <ReferenceIcon page="Layer" /> [`Layer`](./Layer)
- <ReferenceIcon page="Seat" /> [`Seat`](./Seat)
- <ReferenceIcon page="InputDevice" /> [`InputDevice`](./InputDevice)
- <ReferenceIcon page="Process" /> [`Process`](./Process)

Two handles to the same object are `==`.

## Properties

### `owner.data: table` <Badge type="info" text="read only" /> <Badge type="tip" text="kept on reload" /> {#data}

For whatever your config wants to remember: `wm.data` for the config as a whole, the others for one object.

- It holds booleans, numbers, strings, and the types marked <Badge type="tip" text="storable in data" />, in tables or on their own.
- The new config gets copies of tables, and the same windows, outputs, drawables and other objects. One that is gone by then reads nil.
- Anything else, such as a function or a window used as a key, is left out. The new config reads nil there, and the [error box](/guide/debugging#when-the-config-has-an-error) names what was left out.
- It lasts as long as the object. The handler for its going away, such as `closed`, `removed` or `on_exit`, can still read it. After that it reads nil.
- A monitor or device plugged in again starts with empty data.

```lua
wm.data.recent = wm.data.recent or {}

wm.windows:on("new_window", function(window)
	window.data.seen = (window.data.seen or 0) + 1
	window:on("focus", function(_, focused)
		if focused then wm.data.recent.window = window end
	end)
end)
```
