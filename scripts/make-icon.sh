#!/bin/sh
# Render assets/icon.png into assets/Box.icns. The PNG's tile sits on an
# opaque background, so cut it out with a rounded rect and place it on
# Apple's icon grid (824px tile on a 1024px canvas).
set -eu

cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
iconset="$tmp/Box.iconset"
mkdir "$iconset"

cat > "$tmp/render.swift" <<'EOF'
import AppKit
let args = CommandLine.arguments
let src = NSImage(contentsOfFile: args[1])!
let size = CGFloat(Int(args[2])!)
// Tile bounds and corner radius in the source image's pixels (top-left origin).
let px = src.representations[0].pixelsHigh
let scale = CGFloat(px) / src.size.height
let tile = NSRect(x: 101, y: 89, width: 1053, height: 1052)
let radius: CGFloat = 190
let srcRect = NSRect(x: tile.minX / scale, y: (CGFloat(px) - tile.maxY) / scale,
    width: tile.width / scale, height: tile.height / scale)
let k = size / 1024
let dst = NSRect(x: 100 * k, y: 100 * k, width: 824 * k, height: 824 * k)
let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(size), pixelsHigh: Int(size),
    bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
    colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
NSGraphicsContext.current!.imageInterpolation = .high
let r = radius * dst.width / tile.width
NSBezierPath(roundedRect: dst, xRadius: r, yRadius: r).addClip()
src.draw(in: dst, from: srcRect, operation: .copy, fraction: 1)
NSGraphicsContext.restoreGraphicsState()
try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: args[3]))
EOF
swiftc -O -o "$tmp/render" "$tmp/render.swift"

for size in 16 32 128 256 512; do
    "$tmp/render" assets/icon.png $size "$iconset/icon_${size}x${size}.png"
    "$tmp/render" assets/icon.png $((size * 2)) "$iconset/icon_${size}x${size}@2x.png"
done
cp "$iconset/icon_256x256@2x.png" assets/about-icon.png

iconutil -c icns -o assets/Box.icns "$iconset"
echo "Wrote assets/Box.icns"
