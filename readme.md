# box

A native macOS client for [Zellij](https://zellij.dev) built on GPUI

![lazygit running in box](docs/screenshots/lazygit-box.png)

Box draws its own chrome using  instead of relying on Zellij's TUIs

- Sidebar listing all sessions and their tabs
- Command palette
- Native pane titles and close buttons
- Tabs show as busy when a program reports that it's working (OSC 7501 or Zellij's attention status)

## Still Zellij underneath

Box talks to an ordinary Zellij server. You can open the same session from another terminal with `zellij attach`, in a browser with `zellij web`, or over SSH, and your programs keep running after Box quits.

These are the same live session, in Box and in Zellij's web client:

| In box | In `zellij web` |
| --- | --- |
| ![lazygit in box](docs/screenshots/lazygit-box.png) | ![lazygit in the zellij web client](docs/screenshots/lazygit-web.png) |
| ![opencode in box](docs/screenshots/opencode-box.png) | ![opencode in the zellij web client](docs/screenshots/opencode-web.png) |

Box hides Zellij's compact bar in its own window, but other clients still see it.

## Building

Requires Zellij 0.46 or later.

```sh
cargo run -p box
```

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT), at your option.
