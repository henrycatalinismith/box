# Notes

## Deferred rendering details

- Nerd Font icons render as `?` boxes: Menlo lacks them. Use a Nerd Font or a fallback font chain.
- Box-drawing joins (e.g. `╭─`) are slightly misaligned. Draw box-drawing/block glyphs procedurally like other terminals do.
- Box attaches with its own zellij config (`~/Library/Application Support/box/zellij/`), replacing the user's: a layout without tab/status bars, no pane frames, locked mode. It only applies to sessions box creates; pre-existing sessions keep their own layouts and bars.


## Process detection

- Tab icon and name come from the focused pane's `pane_command`, `pane_cwd` and `title` (`list-panes --json --all`).
- Unverified: whether `pane_command` follows a program started from inside a shell (e.g. running `nvim` in zsh). If it doesn't, walk the process tree to find the foreground process.
- Tab names are always generated, so names set with `rename-tab` aren't shown.

## Busy status

- A tab is busy when any of its panes has attention status or a program status of `Working`/`Busy`. Programs report this with OSC 7501 (`printf '\e]7501;state=working:msg=<base64>\e\\'`), and zellij also marks long-running commands as working (`attention.done_threshold_secs`).
- Not yet verified that opencode emits `working` while generating (it has been seen reporting `Done`).

## Zellij 0.46 CLI

`zellij action list-tabs --json` and `list-panes --json --all` expose tab ids, the active tab, running commands, cwd and an `attention` status (Idle/working/done/needs_you). This may cover most of what the planned plugin was for: polling these could provide process detection and busy status without one.
