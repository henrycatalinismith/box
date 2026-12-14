#!/bin/sh
# Build Box.app in target/release.
#
# Usage: scripts/bundle.sh [--install]
#   --install  also copy the bundle to ~/Applications, restarting Box if
#              it's running
#
# Environment:
#   BOX_VERSION    bundle version (defaults to the app crate's version)
#   SIGN_IDENTITY  codesign identity (defaults to an ad-hoc signature)
set -eu

cd "$(dirname "$0")/.."
cargo build --release -p box
# The zellij plugin needs rustup's toolchain for its wasm target, which
# Homebrew's Rust lacks.
(cd plugin && PATH="$(dirname "$(rustup which rustc)"):$PATH" cargo build --release --target wasm32-wasip1)

app=target/release/Box.app
version=${BOX_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' crates/app/Cargo.toml | head -n 1)}
# CFBundleShortVersionString allows at most three components.
short_version=$(echo "$version" | cut -d. -f1-3)

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/box "$app/Contents/MacOS/box"
cp assets/Box.icns "$app/Contents/Resources/Box.icns"
cp plugin/target/wasm32-wasip1/release/box-events.wasm "$app/Contents/Resources/box-events.wasm"

cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>Box</string>
    <key>CFBundleDisplayName</key>
    <string>Box</string>
    <key>CFBundleIdentifier</key>
    <string>se.catalinismith.box</string>
    <key>CFBundleExecutable</key>
    <string>box</string>
    <key>CFBundleIconFile</key>
    <string>Box</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$short_version</string>
    <key>CFBundleVersion</key>
    <string>$version</string>
    <key>LSMinimumSystemVersion</key>
    <string>13.0</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.developer-tools</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF

if [ -n "${SIGN_IDENTITY:-}" ]; then
    codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" "$app"
else
    # Ad-hoc signature so Gatekeeper treats it as a coherent bundle locally.
    codesign --force --sign - "$app" >/dev/null 2>&1 || true
fi

echo "Built $app"

if [ "${1:-}" = "--install" ]; then
    mkdir -p "$HOME/Applications"
    icon_changed=0
    cmp -s assets/Box.icns "$HOME/Applications/Box.app/Contents/Resources/Box.icns" || icon_changed=1
    rm -rf "$HOME/Applications/box.app" "$HOME/Applications/Box.app"
    cp -R "$app" "$HOME/Applications/"
    echo "Installed to ~/Applications/Box.app"

    # macOS caches app icons by path, so a new icon in a reinstalled bundle
    # doesn't show in the Dock or app switcher until it's re-registered and
    # the Dock restarts.
    if [ $icon_changed = 1 ]; then
        /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$HOME/Applications/Box.app"
        killall Dock 2>/dev/null || true
        echo "Refreshed the icon cache"
    fi

    # Restart a running Box so it picks up the new build. Sessions live in
    # the zellij server, so quitting loses nothing.
    if pgrep -xq box; then
        osascript -e 'tell application id "se.catalinismith.box" to quit' >/dev/null 2>&1 || true
        i=0
        while pgrep -xq box && [ $i -lt 50 ]; do
            sleep 0.1
            i=$((i + 1))
        done
        pkill -x box 2>/dev/null || true
        open "$HOME/Applications/Box.app"
        echo "Restarted Box"
    fi
fi
