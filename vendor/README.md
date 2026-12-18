# Vendored crates

## gpui_platform_macos

gpui_platform_macos 0.3.0 from crates.io, with one change in
`src/window.rs`: `a11y_init` tells the new AccessKit adapter whether the
window is focused.

The adapter only learns about focus from key-status and first-responder
changes. Box's window is already key when the adapter is created, so
without this nothing is reported as focused until the window loses and
regains key status. VoiceOver then doesn't follow the terminal, the
palette or the find bar.

Drop this and the `[patch.crates-io]` entry in `Cargo.toml` once gpui
ships a fix.
