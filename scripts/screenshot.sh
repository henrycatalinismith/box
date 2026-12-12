#!/bin/sh
# Regenerate docs/src/screenshots/box.webp and activity.webp (the sidebar in
# its activity view) of Box, and web.webp of the same box session in
# Zellij's web client: a scripted set of
# Zellij sessions, so changes to how Box looks carry over to the docs.
#
# Usage: scripts/screenshot.sh [--app PATH] [--dir DIR]
#   --app  the Box.app to run (default ~/Applications/Box.app)
#   --dir  where to write the images (default docs/src/screenshots)
#
# Everything runs outside Box itself: a private Zellij server (its own
# socket dir), a temporary HOME holding Box's settings and window size,
# and fake programs from docs/demo/bin drawing fixed output. Only the
# spinner frame changes from run to run.
#
# The terminal running this needs Screen Recording and Accessibility
# permission. The web shot needs Node (for npx) and Google Chrome.
set -eu

cd "$(dirname "$0")/.."
repo=$(pwd)
app="$HOME/Applications/Box.app"
dir=docs/src/screenshots
theme=darkstar

while [ $# -gt 0 ]; do
	case $1 in
	--app) app=$2; shift 2 ;;
	--dir) dir=$2; shift 2 ;;
	*) echo "usage: $0 [--app PATH] [--dir DIR]" >&2; exit 2 ;;
	esac
done

# The fake opencode's panels, a shade lighter than the theme's background.
case $theme in
darkstar) export DEMO_PANEL=0e2a32 ;;
catppuccin-mocha) export DEMO_PANEL=313244 ;;
catppuccin-latte) export DEMO_PANEL=e6e9ef ;;
dracula) export DEMO_PANEL=44475a ;;
nord) export DEMO_PANEL=3b4252 ;;
gruvbox-dark) export DEMO_PANEL=3c3836 ;;
tokyo-night) export DEMO_PANEL=24283b ;;
solarized-dark) export DEMO_PANEL=073642 ;;
solarized-light) export DEMO_PANEL=eee8d5 ;;
*) export DEMO_PANEL=1e1e1e ;;
esac

[ -x "$app/Contents/MacOS/box" ] || { echo "no Box at $app (run scripts/bundle.sh --install)" >&2; exit 1; }
zellij=$(command -v zellij) || { echo "zellij isn't on PATH" >&2; exit 1; }
command -v cwebp >/dev/null || { echo "cwebp isn't on PATH (brew install webp)" >&2; exit 1; }

# Kept short: Zellij's socket paths must fit in 104 bytes.
tmp=$(mktemp -d /tmp/box-demo.XXXXXX)
box_pid=
web_port=8083
cleanup() {
	[ -n "$box_pid" ] && kill "$box_pid" 2>/dev/null || true
	ZELLIJ_SOCKET_DIR="$tmp/zj" HOME="$tmp/home" "$zellij" web --stop >/dev/null 2>&1 || true
	ZELLIJ_SOCKET_DIR="$tmp/zj" HOME="$tmp/home" "$zellij" kill-all-sessions --yes >/dev/null 2>&1 || true
	rm -rf "$tmp"
}
trap cleanup EXIT INT TERM

export HOME="$tmp/home" ZELLIJ_SOCKET_DIR="$tmp/zj"
unset ZELLIJ ZELLIJ_SESSION_NAME ZELLIJ_SESSION_ID ZELLIJ_PANE_ID
mkdir -p "$ZELLIJ_SOCKET_DIR" "$HOME/.config/box" "$HOME/Library/Application Support/Box"

cat > "$HOME/.config/box/config.kdl" <<EOF
font-family "Menlo"
font-size 13
theme "$theme"
EOF

cat > "$HOME/Library/Application Support/Box/window.kdl" <<EOF
x 40
y 40
width 1280
height 780
state "windowed"
sidebar-width 260
EOF

# The same zellij config Box writes for itself (see write_config in
# crates/zellij/src/lib.rs), so the sessions start out the way Box
# would have started them. It goes where zellij looks by default:
# passing it with --config makes zellij ignore --layout.
zdir="$HOME/Library/Application Support/box/zellij"
mkdir -p "$zdir" "$HOME/.config/zellij"
cat > "$zdir/layout.kdl" <<EOF
layout {
    default_tab_template {
        children
        pane size=1 borderless=true {
            plugin location="compact-bar"
        }
    }
}
EOF
{
	printf 'default_layout "%s"\n' "$zdir/layout.kdl"
	printf 'default_mode "locked"\npane_frames true\nsimplified_ui true\n'
	printf 'show_startup_tips false\nshow_release_notes false\nweb_sharing "on"\n'
	printf 'theme "%s"\n' "$theme"
	cat "crates/zellij/assets/$theme.kdl"
	# Keep zellij's session card from popping up over the panes.
	printf 'attention {\n    startup_card "never"\n}\n'
	# The web client's font, at twice Box's size: web-screenshot.cjs draws
	# the page at 1x and twice the size to stand in for a 2x screen.
	printf 'web_client {\n    font "Menlo"\n    font_size 26\n}\n'
} > "$HOME/.config/zellij/config.kdl"

# Tell zellij its first-run welcome screen has been seen already.
zstate="$HOME/Library/Application Support/org.Zellij-Contributors.Zellij"
mkdir -p "$zstate"
cat > "$zstate/desktop_integration.json" <<EOF
{
  "launcher": null,
  "icons": [],
  "binary_copy": null,
  "windows": {"start_menu": null, "explorer_item": false, "jump_list": false, "added_to_path": null},
  "repair": {"declined": [], "never": false},
  "flags": ["DesktopAppIntroduced", "WelcomeCardShown", "ExitLineShown", "WizardDismissed", "SetupNeverShow", "RemindersOff"],
  "missing_services": []
}
EOF

# Project directories for the panes to start in. box gets uncommitted
# changes so its lazygit tab shows a diff count.
mkdir -p "$HOME/src/box" "$HOME/src/api" "$HOME/src/website" "$HOME/dotfiles"
(
	cd "$HOME/src/box"
	git init -q
	printf 'one\ntwo\nthree\n' > main.rs
	git add main.rs
	git -c user.name=demo -c user.email=demo@example.com commit -qm init
	printf 'one\n2\nthree\nfour\nfive\n' > main.rs
)

# Sessions are listed oldest first, a second apart, and Box opens the
# first one it sees, so start them in order.
for layout in docs/demo/*.kdl; do
	name=$(basename "$layout" .kdl)
	name=${name#*-}
	(cd "$HOME" && PATH="$repo/docs/demo/bin:$PATH" "$zellij" --layout "$repo/$layout" \
		attach --create-background "$name")
	sleep 1.1
done

"$app/Contents/MacOS/box" >/dev/null 2>&1 &
box_pid=$!

window_id() {
	osascript -l JavaScript -e "
		ObjC.import('CoreGraphics');
		const list = ObjC.deepUnwrap(ObjC.castRefToObject(
			\$.CGWindowListCopyWindowInfo(\$.kCGWindowListOptionOnScreenOnly, 0)));
		const w = list.find(w => w.kCGWindowOwnerPID === $box_pid && w.kCGWindowLayer === 0);
		w ? w.kCGWindowNumber : '';
	"
}

id=
for _ in $(seq 50); do
	id=$(window_id)
	[ -n "$id" ] && break
	sleep 0.2
done
[ -n "$id" ] || { echo "Box's window didn't appear" >&2; exit 1; }

# Let Box attach, poll every session and lay out its panes.
sleep 10

mkdir -p "$dir"

# Convert a capture in $tmp to WebP in $dir. Lossless keeps text crisp.
save() {
	cwebp -quiet -lossless "$tmp/$1.png" -o "$dir/$1.webp"
	echo "wrote $dir/$1.webp"
}

screencapture -l "$id" -o -x "$tmp/box.png"
save box

# Switch the sidebar to the activity view with its shortcut, Cmd-.
# Sending keys needs Accessibility permission for the terminal.
osascript -e "tell application \"System Events\"
	set frontmost of (first process whose unix id is $box_pid) to true
	delay 0.5
	keystroke \".\" using command down
end tell" >/dev/null
sleep 2
screencapture -l "$id" -o -x "$tmp/activity.png"
save activity

# Close Box so the web client is the box session's only client and
# zellij lays it out at the browser's size.
kill "$box_pid"
wait "$box_pid" 2>/dev/null || true
box_pid=

# The web client, in headless Chrome via playwright-core from npx.
"$zellij" web --daemonize --port "$web_port" >/dev/null
token=$("$zellij" web --create-token | grep -o '[0-9a-f-]\{36\}' | head -n 1)
[ -n "$token" ] || { echo "couldn't create a zellij web token" >&2; exit 1; }
npx --yes --package playwright-core@1 sh -c 'NODE_PATH="${PATH%%:*}/.." exec node "$@"' sh \
	scripts/web-screenshot.cjs "http://127.0.0.1:$web_port/box" "$token" "$tmp/web.png" 2>&1 | grep -v '^npm notice' >&2 || true
[ -s "$tmp/web.png" ] || { echo "the web screenshot failed" >&2; exit 1; }
save web
