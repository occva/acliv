#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
source_path="$repo_root/src-tauri/icons/icon.png"
output_path="$repo_root/src-tauri/icons/icon.icns"
tmp_dir="$(mktemp -d)"
trap 'rm -rf "$tmp_dir"' EXIT

if [[ ! -f "$source_path" ]]; then
  echo "Missing macOS icon source: $source_path" >&2
  exit 1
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
let representation = NSBitmapImageRep(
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
)!
representation.size = NSSize(width: size, height: size)

let context = NSGraphicsContext(bitmapImageRep: representation)!
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = context
let rect = NSRect(x: 0, y: 0, width: size, height: size)
NSColor.white.setFill()
rect.fill()
source.draw(in: rect, from: .zero, operation: .sourceOver, fraction: 1.0)
context.flushGraphics()
NSGraphicsContext.restoreGraphicsState()

let data = representation.representation(using: .png, properties: [:])!
try data.write(to: URL(fileURLWithPath: outputPath))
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

echo "Opaque macOS icon ready: $output_path"
