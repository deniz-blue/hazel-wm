# Class `VirtualDeviceRequest`

What [`virtual_device_request`](./Input#virtual_device_request) carries: a program asking for a keyboard or pointer of its own to type or click with, as `wtype`, on-screen keyboards, `wayvnc` and KDE Connect do.

- Unless a handler calls [`request:prevent_default()`](#prevent_default), Hazel makes the [virtual device](./InputDevice#virtual-devices) right away.
- After `prevent_default()` the device waits for [`allow`](#allow) or [`refuse`](#refuse). Its keys, buttons, motion and scrolling are dropped meanwhile, not saved for later.
- `allow` and `refuse` work inside the handler or any time after, such as from a timer or a process callback.
- The first answer counts. Calling either again, or after the program has gone, does nothing.
- A reload asks again about every device still waiting. A refused one stays refused.
- Some input methods make a virtual keyboard to pass keys on, so they ask too.

```lua
wm.input:on("virtual_device_request", function(request)
	if request.created_by ~= "wtype" then request:refuse() end
end)
```

## Properties

### `request.created_by: string` <Badge type="info" text="read only" /> {#created_by}

The program asking, by process name.

- Linux keeps at most 15 characters of it.
- `"unknown"` when it can't be read.
- A program can name its process anything. Don't treat it as proof of who is asking.

### `request.capabilities: InputCapabilities` <Badge type="info" text="read only" /> {#capabilities}

What the device would be: `Set("keyboard")` or `Set("pointer")`. A program that wants both asks twice.

## Methods

### `request:prevent_default() -> nil` {#prevent_default}

Keeps Hazel from making the device on its own. It waits until the config calls [`allow`](#allow) or [`refuse`](#refuse).

### `request:allow() -> nil` {#allow}

Makes the device. [`new_device`](./Input#new_device) fires for it.

### `request:refuse() -> nil` {#refuse}

Turns the program down.

- A keyboard gets the protocol's `unauthorized` error, which disconnects the program, along with any windows it has open.
- The pointer protocol has no such error. The program stays connected, and what its pointer does is dropped.
