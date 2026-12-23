#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
source_path="$repo_root/public/icon.png"
output_path="$repo_root/src-tauri/icons/icon.icns"
stamp_path="$repo_root/src-tauri/icon-source.sha256"
tmp_dir="$(mktemp -d)"
trap 'rm -rf "$tmp_dir"' EXIT

if [[ ! -f "$source_path" ]]; then
  echo "Missing macOS icon source: $source_path" >&2
  exit 1
fi

source_hash="$(cat "$source_path" "$0" | shasum -a 256 | awk '{print $1}')"
if [[ -f "$output_path" && -f "$stamp_path" && "$(cat "$stamp_path")" == "$source_hash" ]]; then
  echo "Opaque full-bleed macOS icon already up to date: $output_path"
  exit 0
fi

opaque_png="$tmp_dir/icon-opaque.png"
SOURCE_PATH="$source_path" OUTPUT_PATH="$opaque_png" swift - <<'SWIFT'
import AppKit
import Foundation

let environment = ProcessInfo.processInfo.environment
let sourcePath = environment["SOURCE_PATH"]!
let outputPath = environment["OUTPUT_PATH"]!

guard let source = NSImage(contentsOfFile: sourcePath) else {
    throw NSError(domain: "acliv.icon", code: 1, userInfo: [NSLocalizedDescriptionKey: "Unable to read icon source"])
}

let size = 1024
guard let representation = NSBitmapImageRep(
    bitmapDataPlanes: nil,
    pixelsWide: size,
    pixelsHigh: size,
    bitsPerSample: 8,
    samplesPerPixel: 4,
    hasAlpha: true,
    isPlanar: false,
    colorSpaceName: .deviceRGB,
    bitmapFormat: [],
    bytesPerRow: 0,
    bitsPerPixel: 0
) else {
    throw NSError(domain: "acliv.icon", code: 2, userInfo: [NSLocalizedDescriptionKey: "Unable to allocate icon bitmap"])
}
representation.size = NSSize(width: size, height: size)

guard let context = NSGraphicsContext(bitmapImageRep: representation) else {
    throw NSError(domain: "acliv.icon", code: 3, userInfo: [NSLocalizedDescriptionKey: "Unable to create icon graphics context"])
}
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = context
let rect = NSRect(x: 0, y: 0, width: size, height: size)
NSColor.white.setFill()
rect.fill()
source.draw(in: rect, from: .zero, operation: .sourceOver, fraction: 1.0)
context.flushGraphics()
NSGraphicsContext.restoreGraphicsState()

guard let data = representation.bitmapData else {
    throw NSError(domain: "acliv.icon", code: 4, userInfo: [NSLocalizedDescriptionKey: "Unable to read icon bitmap data"])
}
let bytesPerRow = representation.bytesPerRow
let samplesPerPixel = representation.samplesPerPixel

// Keep the dark glyph and its antialiasing; replace the rounded tile, shadow and
// transparent margins with a clean full-bleed opaque white background.
var minX = size
var minY = size
var maxX = 0
var maxY = 0
for y in 0..<size {
    let row = data + y * bytesPerRow
    for x in 0..<size {
        let pixel = row + x * samplesPerPixel
        let luminance = (2126 * Int(pixel[0]) + 7152 * Int(pixel[1]) + 722 * Int(pixel[2])) / 10000
        if luminance < 128 {
            minX = min(minX, x)
            minY = min(minY, y)
            maxX = max(maxX, x)
            maxY = max(maxY, y)
        }
    }
}
guard minX <= maxX, minY <= maxY else {
    throw NSError(domain: "acliv.icon", code: 5, userInfo: [NSLocalizedDescriptionKey: "Unable to locate icon glyph"])
}
let padding = 24
let glyphMinX = max(0, minX - padding)
let glyphMinY = max(0, minY - padding)
let glyphMaxX = min(size - 1, maxX + padding)
let glyphMaxY = min(size - 1, maxY + padding)

for y in 0..<size {
    let row = data + y * bytesPerRow
    for x in 0..<size {
        let pixel = row + x * samplesPerPixel
        if x < glyphMinX || x > glyphMaxX || y < glyphMinY || y > glyphMaxY {
            pixel[0] = 255
            pixel[1] = 255
            pixel[2] = 255
        } else if pixel[0] > 200 && pixel[1] > 200 && pixel[2] > 200 {
            pixel[0] = 255
            pixel[1] = 255
            pixel[2] = 255
        }
        if samplesPerPixel > 3 {
            pixel[3] = 255
        }
    }
}

guard let pngData = representation.representation(using: .png, properties: [:]) else {
    throw NSError(domain: "acliv.icon", code: 6, userInfo: [NSLocalizedDescriptionKey: "Unable to encode opaque icon PNG"])
}
try pngData.write(to: URL(fileURLWithPath: outputPath))
SWIFT

iconset_dir="$tmp_dir/icon.iconset"
mkdir -p "$iconset_dir"

create_icon_size() {
  local size="$1"
  local scale2_size="$((size * 2))"
  sips -z "$size" "$size" "$opaque_png" --out "$iconset_dir/icon_${size}x${size}.png" >/dev/null
  sips -z "$scale2_size" "$scale2_size" "$opaque_png" --out "$iconset_dir/icon_${size}x${size}@2x.png" >/dev/null
}

for size in 16 32 128 256 512; do
  create_icon_size "$size"
done

iconutil -c icns "$iconset_dir" -o "$output_path"
printf '%s\n' "$source_hash" > "$stamp_path"

echo "Opaque full-bleed macOS icon ready: $output_path"
