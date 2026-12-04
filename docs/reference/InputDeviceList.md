# Class `InputDeviceList`

Every input device, as `wm.input.devices`, in the order they were plugged in.

Implements: <ReferenceIcon page="ReadonlyList" /> [`ReadonlyList<InputDevice>`](./ReadonlyList)

- Empty while the config first runs. Devices arrive afterwards through [`new_device`](./Input#new_device).
- After a reload the devices are already there, and `new_device` fires for each of them once the config has run.

```lua
for _, device in ipairs(wm.input.devices:to_list()) do
	print(device.name, device.seat and device.seat.name)
end
```

## Methods

### `wm.input.devices:id(id: integer) -> InputDevice?` {#id}

The device with this [`id`](./InputDevice#id).

- nil when there is none.
