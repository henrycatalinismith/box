#!/bin/sh
# Render assets/icon.svg into assets/Box.icns. Run after editing the SVG.
set -eu

cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
iconset="$tmp/Box.iconset"
mkdir "$iconset"

# AppKit renders the SVG with a transparent background, unlike qlmanage.
cat > "$tmp/render.swift" <<'EOF'
import AppKit
let args = CommandLine.arguments
let svg = NSImage(contentsOfFile: args[1])!
let size = Int(args[2])!
let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size,
    bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
    colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
svg.draw(in: NSRect(x: 0, y: 0, width: size, height: size))
NSGraphicsContext.restoreGraphicsState()
try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: args[3]))
EOF
swiftc -O -o "$tmp/render" "$tmp/render.swift"

for size in 16 32 128 256 512; do
    "$tmp/render" assets/icon.svg $size "$iconset/icon_${size}x${size}.png"
    "$tmp/render" assets/icon.svg $((size * 2)) "$iconset/icon_${size}x${size}@2x.png"
done

iconutil -c icns -o assets/Box.icns "$iconset"
echo "Wrote assets/Box.icns"
