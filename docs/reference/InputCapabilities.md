# Class `InputCapabilities`

What kind of device an [InputDevice](./InputDevice) is, from [`device.capabilities`](./InputDevice#capabilities). One device can have several, such as a keyboard with a touchpad built in.

Implements: <ReferenceIcon page="Set" /> [`Set<InputCapability>`](./Set), with the names below. `capabilities.touchpad` reads the same as `capabilities:has("touchpad")`.

```lua
wm.input:on("new_device", function(device)
	if device.capabilities:has("touchpad") then device.tap_to_click = true end
end)
```

## Capabilities

- `keyboard`: has keys.
- `pointer`: moves the pointer: a mouse, touchpad or trackball.
- `touchpad`: a pointer that can be tapped. Only found when Hazel reads devices through libinput, so never when it runs nested in a window.
- `touch`: a touchscreen.
- `tablet_tool`: a pen on a drawing tablet.
- `tablet_pad`: the buttons and rings on a drawing tablet.
- `gesture`: reports swipes and pinches, usually a touchpad.
- `switch`: a lid or tablet-mode switch.

## Methods

### `capabilities:has(name: string) -> boolean` {#has}

Whether the device has this capability.

- false for an unknown name.

### `capabilities:to_list() -> List<string>` {#to_list}

Every capability the device has, in the order above, in a new List.

## Operators

### `capabilities == other -> boolean` {#equals}

True when `other` is a [Set](./Set) of the same names: `device.capabilities == Set("keyboard")` for a plain keyboard.

```lua
for _, device in ipairs(wm.input.devices:to_list()) do
	print(device.name, table.concat(device.capabilities:to_list(), ", "))
end
```
