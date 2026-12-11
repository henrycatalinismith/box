# Helpers shared by the demo's fake programs. Everything they draw is
# fixed text so the screenshot comes out the same on every run.

esc=$'\033'
reset="${esc}[0m"
bold="${esc}[1m"
dim="${esc}[2m"

fg() { printf '%s[38;2;%d;%d;%dm' "$esc" "0x${1:0:2}" "0x${1:2:2}" "0x${1:4:2}"; }
bg() { printf '%s[48;2;%d;%d;%dm' "$esc" "0x${1:0:2}" "0x${1:2:2}" "0x${1:4:2}"; }

# Set the pane title, which Box uses to name agent tabs.
title() { printf '%s]2;%s%s\\' "$esc" "$1" "$esc"; }

# Report a status with OSC 7501, e.g. `status working` or
# `status blocked question "Which database?"`.
status() {
	local fields="state=$1"
	[ -n "${2:-}" ] && fields="$fields:kind=$2"
	[ -n "${3:-}" ] && fields="$fields:msg=$(printf '%s' "$3" | base64)"
	printf '%s]7501;%s%s\\' "$esc" "$fields" "$esc"
}

clear_screen() { printf '%s[0m%s[2J%s[H' "$esc" "$esc" "$esc"; }
at() { printf '%s[%d;%dH' "$esc" "$1" "$2"; }
hide_cursor() { printf '%s[?25l' "$esc"; }

# Fill the rest of the current line with the current background.
eol() { printf '%s[K' "$esc"; }

size() {
	local s
	s=$(stty size 2>/dev/null) || s="24 80"
	rows=${s% *}
	cols=${s#* }
}

# Call `draw` now and whenever the pane is resized, then idle forever.
# Sleeping in the background keeps this shell the pane's foreground
# program, so Box still sees it as opencode, lazygit and so on.
run() {
	hide_cursor
	trap 'size; draw' WINCH
	size
	draw
	while :; do
		sleep 1 &
		wait $! 2>/dev/null
	done
}
