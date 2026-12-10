# Notes

## Deferred rendering details

- Nerd Font icons render as `?` boxes: Menlo lacks them. Use a Nerd Font or a fallback font chain.
- Box-drawing joins (e.g. `╭─`) are slightly misaligned. Draw box-drawing/block glyphs procedurally like other terminals do.
- Box attaches with its own zellij config (`~/Library/Application Support/box/zellij/`), replacing the user's: pane frames on, locked mode, web sharing on, and a layout with a one-row `compact-bar` along the bottom of every tab. Box makes the grid one row taller than its window and never paints that row, so the bar is only seen by other clients (the web client at `zellij web`, or a plain `zellij attach`). The config only applies to sessions box creates; pre-existing sessions keep their own layouts, and only a compact bar at the very bottom is hidden.

## Pane chrome

- Zellij draws pane frames, and box hides them: the terminal only paints each pane's content area (`pane_content_*` from `list-panes`) and native boxes with titles and close buttons fill the frame cells. With frames, zellij gives every pane a top title row and puts one shared divider cell between neighbours, which the boxes split between them.
- Pane positions come from the session poll, plus an extra fetch when the grid changes size. A split or close freezes the screen first: the last terminal frame and the old session list (so the old chrome) stay up until the new positions have arrived and the terminal has gone 50ms without output, or 400ms have passed. A grid resize shortly after a freeze ends (titles added or removed) freezes again. Other resizes, such as dragging the window, draw no chrome until the new positions arrive, rather than drawing it in the old places. Regions that no longer fit the grid are ignored and the whole grid is painted. Box's zellij theme (`crates/zellij/assets/theme.kdl`, zellij's default with frames in the pane background colour) keeps frames invisible whenever they're painted.
- Each box is placed from the pane's content area, reaching halfway into the divider zellij puts between panes. The divider belongs to one of the two panes, so the panes' outer rects can't be used directly.
- Pane titles are 28px with an 8px gap below, the same as the single-pane strip, though zellij only gives them one grid row. Each pane's content is drawn further down by the extra height, once for its own title and once for each pane stacked above it. The grid has fewer rows to make room for the deepest stack. Painting, the cursor and mouse mapping all use these per-pane offsets (`terminal_view::Region`). Panes along the bottom stretch to fill spare height in columns with fewer titles stacked.
- Floating panes aren't given chrome yet. Panes with no frames (sessions from before frames were on) get the old single title strip.


## Process detection

- Tab icon and name come from the focused pane's `pane_command`, `pane_cwd` and `title` (`list-panes --json --all`).
- Unverified: whether `pane_command` follows a program started from inside a shell (e.g. running `nvim` in zsh). If it doesn't, walk the process tree to find the foreground process.
- Tab names are always generated, so names set with `rename-tab` aren't shown.

## Busy status

- A tab is busy when any of its panes has attention status or a program status of `Working`/`Busy`. Programs report this with OSC 7501 (`printf '\e]7501;state=working:msg=<base64>\e\\'`), and zellij also marks long-running commands as working (`attention.done_threshold_secs`).
- Not yet verified that opencode emits `working` while generating (it has been seen reporting `Done`).

## Zellij 0.46 CLI

`zellij action list-tabs --json` and `list-panes --json --all` expose tab ids, the active tab, running commands, cwd and an `attention` status (Idle/working/done/needs_you). This may cover most of what the planned plugin was for: polling these could provide process detection and busy status without one.
