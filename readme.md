<p align="center">
  <img src="assets/about-icon.png" alt="" width="160" height="160">
</p>

<h1 align="center">box</h1>

<p align="center">A native macOS client for <a href="https://zellij.dev">Zellij</a> built on GPUI</p>

Love Zellij but not the config tinkering or the modes and key chords? Love Rex but not the part where it's closed source and VC-funded? Box is for you. It's Zellij under the hood, a beautiful native interface on top, and open source all the way through.

![Box with sessions, agent tabs and a split pane](docs/src/screenshots/box.webp)

Box draws its own chrome using  instead of relying on Zellij's TUIs

- Sidebar listing all sessions and their tabs
- Command palette
- Native pane titles and close buttons
- Tabs show as busy when a program reports that it's working (OSC 7501 or Zellij's attention status)
- Activity view that groups agent tabs from every session into Blocked, Working and Done (Cmd+.)

![The sidebar's activity view](docs/src/screenshots/activity.webp)

## Still Zellij underneath

Box talks to an ordinary Zellij server. You can open the same session from another terminal with `zellij attach`, in a browser with `zellij web`, or over SSH, and your programs keep running after Box quits.

These are the same live session, in Box and in Zellij's web client:

| In box | In `zellij web` |
| --- | --- |
| ![The box session in Box](docs/src/screenshots/box.webp) | ![The same session in the zellij web client](docs/src/screenshots/web.webp) |

Box hides Zellij's compact bar in its own window, but other clients still see it.

## Installing

```sh
brew tap henrycatalinismith/box https://github.com/henrycatalinismith/box
brew install --cask box
```

Homebrew installs Zellij for you. Box runs on Apple Silicon Macs with macOS 13 or later.

Or [download Box.zip](https://github.com/henrycatalinismith/box/releases/latest/download/Box.zip), unzip it and move Box.app to Applications. You'll also need Zellij (`brew install zellij`).

## Building

Requires Zellij 0.46 or later.

```sh
cargo run -p box
```

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT), at your option.
