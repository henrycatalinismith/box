#!/bin/sh
# Measure how much CPU Box and zellij use over a fixed window.
#
# Usage: scripts/measure-cpu.sh [--count] [seconds] [app]
#   --count  also count the zellij processes Box starts, through a logging
#            shim on PATH. The shim costs some CPU itself, so compare CPU
#            numbers only between runs that agree on --count.
#   seconds  how long to run Box for (default 300)
#   app      the bundle to measure (default ~/Applications/Box.app)
#
# Quits any running Box first, since two would share the zellij servers.
# Sessions live in the servers, so nothing is lost.
#
# Reports:
#   box      CPU time of Box plus every child it reaped (its zellij clients)
#   servers  CPU time the zellij servers spent during the window
set -eu

count=
if [ "${1:-}" = "--count" ]; then
    count=1
    shift
fi
seconds=${1:-300}
app=${2:-$HOME/Applications/Box.app}
bin="$app/Contents/MacOS/box"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Total CPU seconds of every zellij server, from ps's [[dd-]hh:]mm:ss.cc.
server_cpu() {
    ps -axo time=,command= | awk '/zellij --server/ && !/awk/ {
        n = split($1, p, /[-:]/); s = 0
        for (i = 1; i <= n; i++) s = s * (i == n - 2 && n == 4 ? 24 : 60) + p[i]
        total += s
    } END { printf "%.2f\n", total }'
}

if pgrep -xq box; then
    osascript -e 'tell application id "se.catalinismith.box" to quit' >/dev/null 2>&1 || true
    i=0
    while pgrep -xq box && [ $i -lt 50 ]; do
        sleep 0.1
        i=$((i + 1))
    done
    pkill -x box 2>/dev/null || true
fi

path=$PATH
if [ -n "$count" ]; then
    real=$(command -v zellij)
    mkdir "$tmp/shim"
    printf '#!/bin/sh\necho "$*" >> %s/calls\nexec %s "$@"\n' "$tmp" "$real" > "$tmp/shim/zellij"
    chmod +x "$tmp/shim/zellij"
    : > "$tmp/calls"
    path="$tmp/shim:$PATH"
fi

before=$(server_cpu)
PATH=$path /usr/bin/time -l "$bin" 2> "$tmp/time" &
timer=$!
sleep 2
osascript -e 'tell application id "se.catalinismith.box" to activate' >/dev/null 2>&1 || true
sleep "$seconds"
osascript -e 'tell application id "se.catalinismith.box" to quit' >/dev/null 2>&1 || pkill -x box || true
wait $timer || true
after=$(server_cpu)

# Clients still running when Box quit weren't reaped; wait for them so the
# servers' numbers settle, and so a relaunch doesn't race them.
sleep 1

user=$(awk '$4 == "user" { print $3 }' "$tmp/time")
sys=$(awk '$6 == "sys" { print $5 }' "$tmp/time")
echo "window   ${seconds}s"
awk -v u="$user" -v s="$sys" -v w="$seconds" \
    'BEGIN { printf "box      %.2fs (user %.2fs, sys %.2fs), %.2f%% of a core\n", u + s, u, s, (u + s) * 100 / w }'
awk -v a="$after" -v b="$before" -v w="$seconds" \
    'BEGIN { printf "servers  %.2fs, %.2f%% of a core\n", a - b, (a - b) * 100 / w }'
if [ -n "$count" ]; then
    calls=$(wc -l < "$tmp/calls" | tr -d ' ')
    awk -v c="$calls" -v w="$seconds" 'BEGIN { printf "spawns   %d zellij processes, %.2f/s\n", c, c / w }'
    echo "by kind:"
    sed -E 's/^--session=[^ ]+ //; s/^(action [a-z-]+|[a-z-]+).*/\1/' "$tmp/calls" | sort | uniq -c | sort -rn
fi

open "$app"
