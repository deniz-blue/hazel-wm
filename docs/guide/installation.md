# Installation

Hazel runs on Linux. Pick one of the two ways below, then [start it](#starting-hazel).

## Install script

```sh
curl -fsSL https://hazel.deniz.blue/install.sh | sh
```

It downloads the latest release build for your machine from GitHub, checks it against the release's checksums, and installs:

- `hazel` to `/usr/local/bin`
- `hazel.desktop` to `/usr/share/wayland-sessions`, so display managers list Hazel
- `hazel-portals.conf` to `/usr/local/share/xdg-desktop-portal`, which picks the [portals](./recipes/session#portals)
- `hazel-session.target` to `/usr/local/share/systemd/user`, which starts your [autostart files](./recipes/session#autostart-files)
- the setup screen and the starter config to `/usr/local/share/hazel`

It asks before it uses `sudo`, and prints what it put where and how to remove it. [Read it first](https://hazel.deniz.blue/install.sh) if you like. `HAZEL_BIN_DIR`, `HAZEL_SESSION_DIR` and `HAZEL_SHARE_DIR` change where the files go.

Release builds are for x86_64. On other machines, build from source.

## From source

Hazel is written in Rust. On Arch:

```sh
sudo pacman -S --needed rust git pkgconf libinput libxkbcommon mesa seatd systemd-libs wayland libglvnd
git clone https://github.com/deniz-blue/hazel-wm
cd hazel-wm
cargo build --release
```

Then install the binary, the session file, the portal config, the session target and the setup screen:

```sh
sudo install -Dm755 target/release/hazel /usr/local/bin/hazel
sudo install -Dm644 packaging/hazel.desktop /usr/share/wayland-sessions/hazel.desktop
sudo install -Dm644 packaging/hazel-portals.conf /usr/local/share/xdg-desktop-portal/hazel-portals.conf
install -Dm644 packaging/hazel-session.target ~/.config/systemd/user/hazel-session.target
sudo install -Dm644 -t /usr/local/share/hazel data/*
```

On other distributions you need the development packages for libinput, libxkbcommon, libgbm, libseat and libudev, plus a recent stable Rust.

## Starting Hazel

- **From a display manager** such as GDM, SDDM or greetd: pick Hazel in the session list.
- **From a tty**: log in and run `hazel session`.
- **Nested**, to try it first: run `hazel run` from a terminal in your current session. It opens as a window.

The first time, there is no `~/.config/hazel/main.lua` yet, so Hazel shows a setup screen. Pick the mod key, tiling or floating windows, and your keyboard layout, then Start. Hazel writes `main.lua` with your picks and switches to it. From then on the file is yours to change: [your first config](./first-config#from-the-setup-screen) explains it.

`hazel session` starts Hazel with its log in `~/.local/state/hazel/hazel.log`, and logs only warnings and errors unless `RUST_LOG` says otherwise. The log of the session before is kept as `hazel.log.old`, so after a crash you can still read it when you log back in.

`hazel` on its own prints the commands it has. `hazel config` prints which `main.lua` Hazel would load and every folder it looked in.

Hazel gets the GPU and input devices through logind, which Arch has by default. Without systemd, run `seatd` and add yourself to its group.

Text drawn by Hazel, such as [title bars](./recipes/drawing#title-bars), uses the fonts installed on the system.
