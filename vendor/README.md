# Vendored crates

## gpui_platform_macos

gpui_platform_macos 0.3.0 from crates.io, with two changes in
`src/window.rs` that VoiceOver needs:

1. `a11y_init` tells the new AccessKit adapter whether the window is
   focused. The adapter only learns about focus from key-status and
   first-responder changes, and Box's window is already key when the
   adapter is created. Without this nothing is reported as focused until
   the window loses and regains key status.

2. `GPUIView` answers `accessibilityFocusedUIElement` by asking its
   superview. AccessKit's `SubclassingAdapter` hooks the window's content
   view, but AppKit asks the first responder, which is the `GPUIView`
   inside it. Without this, assistive technology is told the window is
   the focused element, so VoiceOver doesn't follow focus into the
   terminal, the palette or the find bar.

Drop this and the `[patch.crates-io]` entry in `Cargo.toml` once gpui
ships fixes for both.
