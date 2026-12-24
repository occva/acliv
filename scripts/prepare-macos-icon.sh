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
  echo "macOS icon already up to date: $output_path"
  exit 0
fi

iconset_dir="$tmp_dir/icon.iconset"
mkdir -p "$iconset_dir"

create_icon_size() {
  local size="$1"
  local scale2_size="$((size * 2))"
  sips -z "$size" "$size" "$source_path" --out "$iconset_dir/icon_${size}x${size}.png" >/dev/null
  sips -z "$scale2_size" "$scale2_size" "$source_path" --out "$iconset_dir/icon_${size}x${size}@2x.png" >/dev/null
}

for size in 16 32 128 256 512; do
  create_icon_size "$size"
done

iconutil -c icns "$iconset_dir" -o "$output_path"
printf '%s\n' "$source_hash" > "$stamp_path"

echo "macOS icon ready: $output_path"
