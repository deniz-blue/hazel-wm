# Session

X apps, environment variables for apps, programs to start with the session, and portals for screen sharing and file pickers.

All of these build on [your first config](../first-config). Paste them in the order below: the environment has to be set before the programs that need it start.

## X apps

Hazel has no X support of its own. [xwayland-satellite](https://github.com/Supreeeme/xwayland-satellite) runs X apps as normal Wayland windows. Install it, then:

```lua
local x_display = ":12"

if not wm.is_reload then spawn("xwayland-satellite", { x_display }) end
spawn_env.DISPLAY = x_display
spawn_env._JAVA_AWT_WM_NONREPARENTING = "1"
```

- Everything started with `spawn` from here on gets `DISPLAY`, and so does everything started from those, like apps you run in the terminal.
- Pick another number if `:12` is in use, for example by a second Hazel.
- Apps that systemd or D-Bus start don't see `spawn_env`. On a tty, also call `wm:import_environment({ DISPLAY = x_display })`. Leave it out while nested, because it changes the environment of the session around Hazel.
- X windows arrive through `new_window` like any other, so the rest of your config treats them the same.
- `_JAVA_AWT_WM_NONREPARENTING` stops Java apps from drawing blank grey windows.

## Environment for apps

GTK, Qt and SDL apps pick Wayland by themselves. Electron apps need `ELECTRON_OZONE_PLATFORM_HINT=auto`, which Hazel sets for everything it starts unless your environment already has it.

`spawn_env` adds to that, replaces it, or removes a variable with `false`:

```lua
spawn_env.GTK_THEME = "Adwaita:dark"
spawn_env.ELECTRON_OZONE_PLATFORM_HINT = false
```

Programs started by systemd or D-Bus, rather than by Hazel, don't see `spawn_env`. See below for what they get.

## What systemd and D-Bus see

Portals, notification daemons and other services are started by systemd or D-Bus. `hazel session` on a tty sets these for both once Hazel is ready for apps, so those services find it:

- `WAYLAND_DISPLAY`
- `XDG_CURRENT_DESKTOP`, which is `hazel` unless it was already set when Hazel started
- `XDG_SESSION_TYPE=wayland`

On quit it unsets them in systemd and empties them in D-Bus, which can't unset a variable. A failure is logged and Hazel carries on. `hazel run` and nested Hazel set nothing.

For other variables services need, use [`wm:import_environment`](/reference/Wm#import_environment).

## Autostart

Programs started once per session. Saving the config doesn't start them again.

```lua
local autostart = {
	{ "swaybg", "-c", "#2e3440" },
	{ "nm-applet", "--indicator" },
	{ "wl-paste", "--watch", "cliphist", "store" },
	{ "/usr/lib/polkit-gnome/polkit-gnome-authentication-agent-1" },
}

if not wm.is_reload then
	for _, command in ipairs(autostart) do
		spawn(command[1], { table.unpack(command, 2) })
	end
end
```

- A program that isn't installed is logged, and the rest still start.
- Programs Hazel started get SIGTERM when it quits.
- For a program that should restart when it crashes, a systemd user service is the better fit.

### Autostart files

- With `hazel session` on a tty, systemd starts the `.desktop` files in `~/.config/autostart` and `/etc/xdg/autostart` through `hazel-session.target`. `hazel run` and nested Hazel start none of them.
- Logging into Hazel stops a running `graphical-session.target`, and with it any other desktop session you have open.
- A file in `~/.config/autostart` replaces the one with the same name in `/etc/xdg/autostart`.
- An entry doesn't start with `Hidden=true`, or when its `OnlyShowIn` or `NotShowIn` rules out `XDG_CURRENT_DESKTOP`, which is `hazel`. systemd also leaves out an entry with `X-systemd-skip=true`, or whose `TryExec` program is missing.
- systemd ignores `X-GNOME-Autostart-enabled=false`, so such an entry still starts.
- To turn one off, add `Hidden=true` to it in `~/.config/autostart`. For one from `/etc/xdg/autostart`, copy it there first. It takes effect the next time Hazel starts.
- Each entry runs as a user service. `systemctl --user list-units 'app-*@autostart.service'` lists them.
- They get the variables [systemd and D-Bus see](#what-systemd-and-d-bus-see), not `spawn_env`.
- A source build needs `packaging/hazel-session.target` copied into `~/.config/systemd/user/`.

## Portals

Screen sharing, screenshots in Flatpak apps, and file pickers go through xdg-desktop-portal. Install it with the two portals Hazel's install picks:

```sh
sudo pacman -S xdg-desktop-portal xdg-desktop-portal-wlr xdg-desktop-portal-gtk
```

The wlr portal shares an output or a single window, and asks which in a list shown by wmenu, wofi, rofi, bemenu, mew or fuzzel, the first of them that is installed. With none of them it cannot ask and the share fails. `man xdg-desktop-portal-wlr` says how to pick another chooser. The gtk portal does the rest, such as file pickers.

To pick other portals, write `~/.config/xdg-desktop-portal/hazel-portals.conf`. It replaces the one Hazel installs.

## All of them

```lua
local x_display = ":12"

if not wm.is_reload then spawn("xwayland-satellite", { x_display }) end
spawn_env.DISPLAY = x_display
spawn_env._JAVA_AWT_WM_NONREPARENTING = "1"

local autostart = {
	{ "swaybg", "-c", "#2e3440" },
	{ "nm-applet", "--indicator" },
	{ "wl-paste", "--watch", "cliphist", "store" },
	{ "/usr/lib/polkit-gnome/polkit-gnome-authentication-agent-1" },
}

if not wm.is_reload then
	for _, command in ipairs(autostart) do
		spawn(command[1], { table.unpack(command, 2) })
	end
end
```
