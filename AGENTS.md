# Agent notes

After making changes, always build and install the app bundle with
`scripts/bundle.sh --install` (not just `cargo build`). The user runs
`~/Applications/Box.app`, so that copy must be up to date.

## Debugging zellij

Box records every zellij call it makes, its push pipes, the session watch
and the zellij servers on the machine, always. Start any investigation of
lag, missing tabs, stuck sessions or zellij misbehaving with:

- `scripts/debug.sh`: a summary, with a list of problems found.
- `scripts/debug.sh json`: the full snapshot, rewritten every 2 s at
  `~/Library/Application Support/box/debug/state.json`. If it's older
  than a few seconds, Box itself is hung.
- `scripts/debug.sh tail`, `slow [ms]`, `failed`, `events`: the call and
  event logs (`calls.jsonl`, `events.jsonl` in the same directory).
- `scripts/debug.sh servers`: zellij servers' threads and open files,
  read with `ps` and `lsof`, so it works without Box.

To reproduce a slow or stuck server, launch Box with
`BOX_DEBUG_FAULTS`, e.g. `'action go-to-tab-by-id=3000,action list-tabs@box=hang'`
(see `crates/zellij/src/debug.rs`) instead of putting a zellij wrapper on
PATH.
