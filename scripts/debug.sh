#!/bin/sh
# Inspect what Box and zellij are doing. Box writes its diagnostics to
# ~/Library/Application Support/box/debug/ (see crates/zellij/src/debug.rs).
#
#   scripts/debug.sh            summary: problems, sessions, call timings, servers
#   scripts/debug.sh json       the full state.json
#   scripts/debug.sh problems   just the problems, one per line
#   scripts/debug.sh tail       follow zellij calls as they happen
#   scripts/debug.sh slow [ms]  logged calls that took at least ms (default 500)
#   scripts/debug.sh failed     logged calls that failed or timed out
#   scripts/debug.sh events     the event log (pipes, Box starting, ...)
#   scripts/debug.sh servers    zellij servers, read straight from the system,
#                               so it works even if Box is hung or not running
set -eu

dir="$HOME/Library/Application Support/box/debug"
state="$dir/state.json"
calls="$dir/calls.jsonl"

need_jq() {
  command -v jq >/dev/null || { echo "debug.sh needs jq (brew install jq)" >&2; exit 1; }
}

need_state() {
  [ -f "$state" ] || { echo "No $state: is Box running?" >&2; exit 1; }
  age=$(( $(date +%s) - $(stat -f %m "$state") ))
  if [ "$age" -gt 10 ]; then
    echo "warning: state.json is ${age}s old; Box may be hung or not running" >&2
  fi
}

case "${1:-summary}" in
  json)
    need_state
    cat "$state"
    ;;
  problems)
    need_jq; need_state
    jq -r '.problems[]' "$state"
    ;;
  tail)
    need_jq
    tail -n 20 -F "$calls" | jq -r --unbuffered \
      '"\(.at/1000 | strftime("%H:%M:%S")) \(.took_ms|tostring|.[0:7]) ms \(.outcome) \(.session // "-") \(.command)\(if .detail then " — " + .detail else "" end)"'
    ;;
  slow)
    need_jq
    jq -c --argjson ms "${2:-500}" 'select(.took_ms >= $ms)' "$calls"
    ;;
  failed)
    need_jq
    jq -c 'select(.outcome != "ok")' "$calls"
    ;;
  events)
    need_jq
    jq -r '"\(.at/1000 | strftime("%H:%M:%S")) \(.kind) \(.session // "") \(.detail)"' "$dir/events.jsonl"
    ;;
  servers)
    ps -axww -o pid=,ppid=,etime=,command= | awk '$4 ~ /(^|\/)zellij$/' | while read -r pid ppid etime cmd; do
      case "$cmd" in
        *" --server "*)
          threads=$(ps -M -p "$pid" | tail -n +2 | wc -l | tr -d ' ')
          files=$(lsof -n -P -p "$pid" 2>/dev/null | tail -n +2 | wc -l | tr -d ' ')
          echo "server pid=$pid up=$etime threads=$threads files=$files socket=${cmd##* --server }"
          ;;
        *)
          [ "$ppid" = 1 ] && orphan=" ORPHAN" || orphan=""
          echo "client pid=$pid ppid=$ppid up=$etime$orphan $cmd"
          ;;
      esac
    done
    echo
    zellij list-sessions --no-formatting 2>&1 || true
    ;;
  summary)
    need_jq; need_state
    jq -r '
      def pad(n): tostring | (. + (" " * n))[0:n];
      def rpad(n): tostring | ((" " * n) + .)[-n:];
      "Problems:",
      (if (.problems | length) == 0 then "  none" else (.problems[] | "  • " + .) end),
      "",
      "Sessions:",
      (.app.sessions // [])[] as $s
        | "  \($s.name | pad(24)) tabs \($s.tabs | rpad(3))  failed reads \($s.failed_reads)\(if $s.stuck then "  NOT RESPONDING" else "" end)\(if $s.name == (.app.active // "") then "  (shown)" else "" end)",
      "",
      "zellij calls in the last minute:",
      (.stats_1m | to_entries[] | "  \(.key | pad(28)) n=\(.value.count | rpad(4)) failed=\(.value.failed) p50=\(.value.p50_ms)ms p95=\(.value.p95_ms)ms max=\(.value.max_ms)ms"),
      "",
      "Running now:",
      (if (.in_flight | length) == 0 then "  nothing" else (.in_flight[] | "  \(.running_ms)ms \(.session // "-") \(.command)") end),
      "",
      "Push pipes:",
      (.pipes[] | "  \(.session | pad(24)) \(.state) updates=\(.updates)\(if (.silent_in_a_row // 0) > 0 then " silent=\(.silent_in_a_row)" else "" end)\(if .closed_because then " (" + .closed_because + ")" else "" end)"),
      "",
      "Servers:",
      (.servers[] | "  pid \(.pid | pad(7)) \(.session // "?" | pad(22)) listed \(.listed_as | pad(9)) threads=\(.threads) files=\(.open_files)\(if .cpu_percent then " cpu=\(.cpu_percent)%" else "" end) up=\(.elapsed)\(if .own_socket_dir then "" else " (other socket dir)" end)"),
      (if (.orphans | length) > 0 then "", "Orphans:", (.orphans[] | "  \(.pid) \(.kind) \(.command)") else empty end),
      "",
      "zellij \(.env.zellij_version // "?") at \(.env.zellij_path // "?"), open file limit \(.env.open_file_limit[0])"
    ' "$state"
    ;;
  *)
    sed -n '2,14p' "$0" | sed 's/^# \{0,1\}//'
    exit 1
    ;;
esac
