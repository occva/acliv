#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
# 输入必须是标准 1024 图标：圆角主体居中约 824px，无外投影/半透明晕。
# 非正方形或带外投影的源图在较新 macOS 上会被套灰底板并缩小。
src="resources/icons/icon.png"
out="resources/icons/icon.icns"
work="$(mktemp -d "${TMPDIR:-/tmp}/acliv-icns.XXXXXX")"
iconset="$work/AppIcon.iconset"
trap 'rm -rf "$work"' EXIT

width="$(sips -g pixelWidth "$src" | awk '/pixelWidth/ {print $2}')"
height="$(sips -g pixelHeight "$src" | awk '/pixelHeight/ {print $2}')"
[[ "$width" == "1024" && "$height" == "1024" ]] || {
  echo "icon.png must be 1024x1024 (got ${width}x${height})" >&2
  exit 1
}
# 不生成 16px / 32px 档：较新 macOS 会给极小的透明圆角图标补灰底或底板，
# 缺少该档时系统从 64px（icon_32x32@2x）缩小；1024 为原生 @2x 512 档。
mkdir -p "$iconset"
cp "$src" "$iconset/icon_512x512@2x.png"
for spec in \
  64:icon_32x32@2x.png \
  128:icon_128x128.png \
  256:icon_128x128@2x.png \
  256:icon_256x256.png \
  512:icon_256x256@2x.png \
  512:icon_512x512.png; do
  size="${spec%%:*}"
  name="${spec#*:}"
  sips -z "$size" "$size" "$src" --out "$iconset/$name" >/dev/null
done

iconutil -c icns "$iconset" -o "$out"
echo "generated $out from $src"
