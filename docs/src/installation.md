# Installation

Box runs on Apple Silicon Macs with macOS 13 (Ventura) or later, and needs Zellij 0.46 or later.

## Homebrew

```sh
brew tap henrycatalinismith/box https://github.com/henrycatalinismith/box
brew install --cask box
```

Homebrew installs Zellij for you.

To update:

```sh
brew upgrade --cask box
```

## Download

[Download Box.zip](https://github.com/henrycatalinismith/box/releases/latest/download/Box.zip), unzip it and move Box.app to Applications. You'll also need Zellij:

```sh
brew install zellij
```

## Building from source

You'll need Rust and Zellij 0.46 or later.

```sh
git clone https://github.com/henrycatalinismith/box
cd box
scripts/bundle.sh --install
```

This builds Box and installs it to `~/Applications/Box.app`. To preview these docs, run `mdbook serve docs --open`.

## Uninstalling

```sh
brew uninstall --zap --cask box
```

`--zap` also removes Box's files in `~/Library/Application Support`. Your settings and projects in `~/.config/box` are left alone.
