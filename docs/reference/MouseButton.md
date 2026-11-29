# Enum `MouseButton`

A pointer button, as in [`event.button`](./PointerButtonEvent#button) and [`pointer:button`](./Pointer#button). The `Button` global holds the named ones; any other name, such as `Button.Side`, is an error.

```lua
wm.input:on("pointer_button", function(event)
	if event.button == Button.Middle and event.state == "Pressed" and event.modifiers.super then
		local target = event.pointer:window_under()
		if target then target:raise() end
	end
end)
```

## Values

### `Button.Left` {#Left}

Code 272.

### `Button.Right` {#Right}

Code 273.

### `Button.Middle` {#Middle}

Code 274, pressing the wheel on most mice.

### `Button.Back` {#Back}

Code 278. Most mice send their back side button as code 275 instead. Both are named `"Back"` and both are `==` to `Button.Back`, so one check covers either mouse. Pressing `Button.Back` with `pointer:button` sends 278.

### `Button.Forward` {#Forward}

Code 277. Most mice send their forward side button as code 276 instead. Both are named `"Forward"` and both are `==` to `Button.Forward`. Pressing `Button.Forward` with `pointer:button` sends 277.

## Operators

### `button == other -> boolean` {#equals}

True when `other` is a MouseButton with the same code or the same name, so 275 and 278 both equal `Button.Back`. Lua only uses this when both sides are userdata, so comparing with a string or a number, as in `event.button == "Left"` or `event.button == 272`, is always false. Use `tostring(button)` for names.

### `tostring(button) -> string` {#tostring}

The button's name: `"Left"`, `"Right"`, `"Middle"`, `"Back"` or `"Forward"`, or `"Unknown(code)"` for any other button.

```lua
local name = tostring(Button.Middle)
```

### `button .. string -> string` {#concat}

Joins the button's name with a string on either side.

```lua
local label = "pressed " .. Button.Left
```

## Codes

Wherever Hazel takes a MouseButton, a Linux input code works as well: `pointer:button(275, "pressed")` presses the side button. [`pointer:buttons()`](./Pointer#buttons) gives codes, not MouseButton values.
