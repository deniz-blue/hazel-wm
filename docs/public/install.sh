#!/bin/sh
set -eu

release_url="${HAZEL_RELEASE_URL:-https://github.com/deniz-blue/hazel-wm/releases/latest/download}"
bin_dir="${HAZEL_BIN_DIR:-/usr/local/bin}"
session_dir="${HAZEL_SESSION_DIR:-/usr/share/wayland-sessions}"
share_dir="${HAZEL_SHARE_DIR:-/usr/local/share}"
portal_config="$share_dir/xdg-desktop-portal/hazel-portals.conf"
session_target="$share_dir/systemd/user/hazel-session.target"
data_dir="$share_dir/hazel"

fail() {
	printf 'hazel install: %s\n' "$*" >&2
	exit 1
}

for tool in curl tar sha256sum install; do
	command -v "$tool" >/dev/null 2>&1 || fail "needs $tool"
done

case "$(uname -s)" in
	Linux) ;;
	*) fail "Hazel runs on Linux only" ;;
esac
case "$(uname -m)" in
	x86_64) archive="hazel-x86_64-linux" ;;
	*) fail "there is no release build for $(uname -m); build it from source: https://hazel.deniz.blue/guide/installation#from-source" ;;
esac

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
trap 'exit 1' INT TERM

printf 'Downloading %s\n' "$release_url/$archive.tar.gz"
curl -fsSL -o "$work/$archive.tar.gz" "$release_url/$archive.tar.gz" ||
	fail "couldn't download $archive.tar.gz"
curl -fsSL -o "$work/SHA256SUMS" "$release_url/SHA256SUMS" ||
	fail "couldn't download SHA256SUMS"

grep " $archive.tar.gz\$" "$work/SHA256SUMS" > "$work/expected" ||
	fail "SHA256SUMS has no line for $archive.tar.gz"
(cd "$work" && sha256sum -c --status expected) ||
	fail "$archive.tar.gz doesn't match its checksum; nothing was installed"

tar -xzf "$work/$archive.tar.gz" -C "$work"
files="$work/$archive"
sed "s|^Exec=.*|Exec=$bin_dir/hazel session|" "$files/hazel.desktop" > "$work/hazel.desktop"

writable() {
	dir="$1"
	while [ ! -d "$dir" ]; do dir="$(dirname "$dir")"; done
	[ -w "$dir" ]
}

as_root=""
if [ "$(id -u)" -ne 0 ] && ! { writable "$bin_dir" && writable "$session_dir" && writable "$share_dir"; }; then
	if command -v sudo >/dev/null 2>&1; then
		as_root="sudo"
	elif command -v doas >/dev/null 2>&1; then
		as_root="doas"
	else
		fail "$bin_dir, $session_dir or $share_dir needs root, and there is no sudo or doas"
	fi
	printf 'Installing to %s, %s and %s needs root. Use %s? [y/N] ' "$bin_dir" "$session_dir" "$share_dir" "$as_root"
	answer=""
	{ read -r answer < /dev/tty; } 2>/dev/null || true
	case "$answer" in
		y | Y | yes) ;;
		*) fail "stopped; nothing was installed" ;;
	esac
fi

$as_root install -Dm755 "$files/hazel" "$bin_dir/hazel"
$as_root install -Dm644 "$work/hazel.desktop" "$session_dir/hazel.desktop"
$as_root install -Dm644 "$files/hazel-portals.conf" "$portal_config"
$as_root install -Dm644 "$files/hazel-session.target" "$session_target"
$as_root install -Dm644 -t "$data_dir" "$files"/data/*

cat <<EOF

Installed:
  $bin_dir/hazel; "hazel session" starts Hazel with its log in ~/.local/state/hazel/hazel.log
  $session_dir/hazel.desktop, so display managers list Hazel
  $portal_config, which picks the portals for screen sharing and file pickers
  $session_target, which starts your autostart apps with Hazel
  $data_dir, the setup screen Hazel shows until you have a config

Next, start Hazel: https://hazel.deniz.blue/guide/installation#starting-hazel
To remove Hazel: ${as_root:+$as_root }rm -r $bin_dir/hazel $session_dir/hazel.desktop $portal_config $session_target $data_dir
EOF
