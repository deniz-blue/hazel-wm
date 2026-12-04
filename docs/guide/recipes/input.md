# Input

Keyboard layout, media keys, screenshots, the cursor, the touchpad and programs that type for you.

All of them build on [your first config](../first-config).

## Keyboard layout and repeat

```lua
wm.input:on("new_device", function(device)
	if device.capabilities:has("keyboard") then
		device.keyboard_layout = "us"
		device.key_repeat_rate = 30
		device.key_repeat_delay = 300
	end
end)
```

- `keyboard_layout` takes the names `setxkbmap` takes, such as `"de"` or `"us,ru"`.
- `new_device` fires for each device when it is plugged in, and again for every device when you save the config. Delete a line and save, and that setting goes back to its default.
- Each keyboard keeps its own layout. To give one keyboard another layout, check `device.name` first.
- Bindings match `event.raw_key`, the key without Shift or the layout's other levels. `mod` + Q works the same on a Russian layout.

## Media keys

Volume through PipeWire's `wpctl`, brightness through `brightnessctl`, players through `playerctl`. Swap in the tools you use.

```lua
local media_keys = {
	XF86AudioRaiseVolume = { "wpctl", "set-volume", "-l", "1", "@DEFAULT_AUDIO_SINK@", "5%+" },
	XF86AudioLowerVolume = { "wpctl", "set-volume", "@DEFAULT_AUDIO_SINK@", "5%-" },
	XF86AudioMute = { "wpctl", "set-mute", "@DEFAULT_AUDIO_SINK@", "toggle" },
	XF86AudioPlay = { "playerctl", "play-pause" },
	XF86AudioNext = { "playerctl", "next" },
	XF86AudioPrev = { "playerctl", "previous" },
	XF86MonBrightnessUp = { "brightnessctl", "set", "5%+" },
	XF86MonBrightnessDown = { "brightnessctl", "set", "5%-" },
}

for key, command in pairs(media_keys) do
	bind(Modifiers(), key, function()
		spawn(command[1], { table.unpack(command, 2) })
	end)
end
```

- `bind(Modifiers(), ...)` is a key with no modifiers held. Caps Lock and Num Lock don't count as modifiers.
- `spawn` runs the program directly, with no shell. A program that isn't installed is logged.

## Screenshots

Print saves the whole screen to `~/Pictures`, Shift + Print copies an area you pick. It uses `grim`, `slurp` and `wl-copy`.

```lua
bind(Modifiers(), "Print", function()
	Process.shell("mkdir -p ~/Pictures && grim ~/Pictures/$(date +%Y-%m-%d_%H-%M-%S).png")
end)
bind(Modifiers("shift"), "Print", function()
	Process.shell('grim -g "$(slurp)" - | wl-copy')
end)
```

[`Process.shell`](/reference/Process#shell) runs a command line through `/bin/sh`, for the pipe and the `$(...)`.

## The cursor

```lua
wm.input:on("new_pointer", function(pointer)
	pointer.cursor.theme = "Adwaita"
	pointer.cursor.size = 24
end)
```

Without these, Hazel uses `XCURSOR_THEME` and `XCURSOR_SIZE` from its environment. Apps that draw their own cursor read those variables too, so set them before starting Hazel as well if your apps' cursors don't match.

## Touchpad

Tap to click, and natural scrolling, where the content follows your fingers. Mice keep their wheel as it is.

```lua
wm.input:on("new_device", function(device)
	if device.capabilities:has("touchpad") then
		device.tap_to_click = true
		device.natural_scroll = true
	end
end)
```

- These are libinput settings, so they only exist for devices Hazel reads through libinput: on a TTY, not in a nested window.
- Setting one on a device that doesn't have it is an error, which is why the recipe checks for `"touchpad"` first.

## Touchpad swipes

A three-finger swipe left or right switches workspace.

Needs [Workspaces](./layouts#workspaces).

```lua
local swiped = 0

wm.input:on("pointer_gesture", function(event)
	if event.kind ~= "swipe" or event.fingers ~= 3 then return end
	if event.phase == "begin" then
		event:prevent_default()
		swiped = 0
	elseif event.phase == "update" then
		swiped = swiped + event.delta.x
	elseif not event.cancelled and math.abs(swiped) > 100 and wm.data.workspaces then
		local step = swiped < 0 and 1 or -1
		wm:emit("show_workspace", (wm.data.workspaces.current - 1 + step) % 9 + 1)
	end
end)
```

`prevent_default()` on the `begin` keeps the whole swipe from the app under the pointer. Two-finger scrolling isn't a gesture and still reaches apps.

## Asking before a program types for you

`wtype`, on-screen keyboards, `wayvnc` and KDE Connect make [virtual devices](/reference/InputDevice#virtual-devices), and Hazel lets them. To be asked first, with a notification that has two buttons:

```lua
local asking = {}

local function answer(request, allowed)
	if allowed then request:allow() else request:refuse() end
end

wm.input:on("virtual_device_request", function(request)
	request:prevent_default()
	wm.data.may_control_input = wm.data.may_control_input or {}
	local program = request.created_by
	local remembered = wm.data.may_control_input[program]
	if remembered ~= nil then return answer(request, remembered) end
	if asking[program] then return table.insert(asking[program], request) end

	local choice
	Process.spawn("notify-send", { "-A", "allow=Allow", "-A", "refuse=Refuse", program .. " wants to control input" }, {
		on_stdout = function(line) choice = line end,
		on_exit = function()
			if choice then wm.data.may_control_input[program] = choice == "allow" end
			for _, waiting in ipairs(asking[program]) do answer(waiting, choice == "allow") end
			asking[program] = nil
		end,
	})
	asking[program] = { request }
end)
```

- It needs `notify-send` and a notification daemon that shows buttons, such as `mako` or `dunst`.
- `prevent_default()` comes first. If anything after it fails, the device keeps waiting and what it does is dropped.
- The answer is remembered by program name in `wm.data`, until Hazel quits. Closing the notification refuses once and remembers nothing.
- A program that wants a keyboard and a pointer gets one notification for both.
- Any program can take another's name, so a remembered Allow is only as good as the programs you run.
- What a program sends while the notification is up is lost. `wtype` doesn't wait, so its first run types nothing.

## All of them

```lua
wm.input:on("new_device", function(device)
	if device.capabilities:has("keyboard") then
		device.keyboard_layout = "us"
		device.key_repeat_rate = 30
		device.key_repeat_delay = 300
	end
end)

local media_keys = {
	XF86AudioRaiseVolume = { "wpctl", "set-volume", "-l", "1", "@DEFAULT_AUDIO_SINK@", "5%+" },
	XF86AudioLowerVolume = { "wpctl", "set-volume", "@DEFAULT_AUDIO_SINK@", "5%-" },
	XF86AudioMute = { "wpctl", "set-mute", "@DEFAULT_AUDIO_SINK@", "toggle" },
	XF86AudioPlay = { "playerctl", "play-pause" },
	XF86AudioNext = { "playerctl", "next" },
	XF86AudioPrev = { "playerctl", "previous" },
	XF86MonBrightnessUp = { "brightnessctl", "set", "5%+" },
	XF86MonBrightnessDown = { "brightnessctl", "set", "5%-" },
}

for key, command in pairs(media_keys) do
	bind(Modifiers(), key, function()
		spawn(command[1], { table.unpack(command, 2) })
	end)
end

bind(Modifiers(), "Print", function()
	Process.shell("mkdir -p ~/Pictures && grim ~/Pictures/$(date +%Y-%m-%d_%H-%M-%S).png")
end)
bind(Modifiers("shift"), "Print", function()
	Process.shell('grim -g "$(slurp)" - | wl-copy')
end)

wm.input:on("new_pointer", function(pointer)
	pointer.cursor.theme = "Adwaita"
	pointer.cursor.size = 24
end)

wm.input:on("new_device", function(device)
	if device.capabilities:has("touchpad") then
		device.tap_to_click = true
		device.natural_scroll = true
	end
end)

local swiped = 0

wm.input:on("pointer_gesture", function(event)
	if event.kind ~= "swipe" or event.fingers ~= 3 then return end
	if event.phase == "begin" then
		event:prevent_default()
		swiped = 0
	elseif event.phase == "update" then
		swiped = swiped + event.delta.x
	elseif not event.cancelled and math.abs(swiped) > 100 and wm.data.workspaces then
		local step = swiped < 0 and 1 or -1
		wm:emit("show_workspace", (wm.data.workspaces.current - 1 + step) % 9 + 1)
	end
end)

local asking = {}

local function answer(request, allowed)
	if allowed then request:allow() else request:refuse() end
end

wm.input:on("virtual_device_request", function(request)
	request:prevent_default()
	wm.data.may_control_input = wm.data.may_control_input or {}
	local program = request.created_by
	local remembered = wm.data.may_control_input[program]
	if remembered ~= nil then return answer(request, remembered) end
	if asking[program] then return table.insert(asking[program], request) end

	local choice
	Process.spawn("notify-send", { "-A", "allow=Allow", "-A", "refuse=Refuse", program .. " wants to control input" }, {
		on_stdout = function(line) choice = line end,
		on_exit = function()
			if choice then wm.data.may_control_input[program] = choice == "allow" end
			for _, waiting in ipairs(asking[program]) do answer(waiting, choice == "allow") end
			asking[program] = nil
		end,
	})
	asking[program] = { request }
end)
```
