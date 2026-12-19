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

## Opening tabs

- ⌘T presses are queued per session and sent to zellij one `new-tab` at a time, with one session read once the queue is empty. Sent all at once (one `zellij action` process per press), they queue up inside the server: a burst of ~30 took up to ~1 s each and most hit zellij's own "did not complete within 1s, its outcome is unknown", though the tabs were usually still created.
- Dead end: optimistic placeholder tabs. Box showed a "New Tab" row with a spinner and a blank "Waiting for zellij…" pane straight away, swapping each placeholder for the next tab zellij listed. It felt instant, but it meant box keeping its own idea of which tabs exist and which is active, and fighting zellij over focus: each `new-tab` focuses the tab it makes, the concurrent calls finished in any order, and after a burst zellij's plugin pushes still reported the active tab jumping through the new tabs at random for a second or so (seemingly as the short-lived `zellij action` clients went away). Pinning the newest placeholder, switching to its tab at the end and dropping stale lists each helped but didn't stop the highlight dancing. Sending the calls one at a time fixed both the lag and the dancing, so zellij stays the only source of tab state.
- Untried: batching a burst into one call, either `new-tab --layout` with a layout of several tabs (unverified that 0.46 opens them all) or asking box's plugin to open them with `new_tabs_with_layout`.

## OSC 508 (semantic trees)

Box implements the terminal side of the OSC 508 draft 0.3.2: `crates/osc508` is the protocol, `crates/app/src/semantic.rs` grafts trees under the terminal for VoiceOver.

- zellij drops OSC 508 and doesn't answer the support query, so programs in panes reach Box over the socket (`~/Library/Application Support/box/osc508/osc508.sock`, in `OSC508_SOCKET` for zellij servers Box starts). Sessions started by an older Box don't have the variable, so Box also links the draft's well-known path, `~/Library/Application Support/osc508/socket`, to it. The last terminal started owns that link.
- The escape-sequence transport runs on the terminal's own output, so it only sees what zellij itself sends. It's there for a multiplexer that speaks the protocol.
- `cargo run -p osc508 --example demo` is a small history search to try it with. `--example bridge -- <program>` runs a program that only speaks escape sequences, and carries them to Box over the socket.
- Trees are asked for while something is using the window's accessibility tree. `BOX_OSC508_DEMAND=always` asks for them regardless.
- `scripts/debug.sh events | grep osc508` shows sessions, demands, full updates, rejected updates and why, and actions. Tree content is never logged.
- Not sent to programs: `focus`, because VoiceOver asks for it just by moving its cursor, and `dismiss`, which AccessKit lacks. AccessKit's macOS adapter (0.26) doesn't expose expanded state or custom actions, or positions, which Box adds to the description ("2 of 3") instead. `terminal` nodes don't show their cells yet.
- Actions-only connections get the actions for trees another connection sent for the same pane. A tree in the terminal's own output comes from a multiplexer with its own node ids, so its actions always go back the same way.
- A program that mentions tmux as well as zellij in its hello is only used if its nearest multiplexer process is zellij, so that the tmux variables must be inherited. Otherwise its tree could cover an unknown part of the pane.
- The socket still takes the hello from before draft 0.3.2 (`mux`, `session` and `pane` as strings), until the Go library has changed over.
- Remote sessions aren't covered: the socket isn't forwarded over ssh.
