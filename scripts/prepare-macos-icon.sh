#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
icon_path="$repo_root/src-tauri/icons/AppIcon.icon"
output_dir="$repo_root/src-tauri/target/macos-icon"

actool_major="$(xcrun actool --version --output-format human-readable-text | awk '/short-bundle-version:/ { split($2, version, "."); print version[1] }')"
if [[ ! "$actool_major" =~ ^[0-9]+$ ]] || (( actool_major < 26 )); then
  echo "macOS icon packaging requires Xcode 26 or newer (select it with xcode-select or DEVELOPER_DIR)." >&2
  exit 1
fi

mkdir -p "$output_dir"
xcrun actool "$icon_path" \
  --compile "$output_dir" \
  --output-format human-readable-text \
  --output-partial-info-plist "$output_dir/Info.plist" \
  --app-icon AppIcon \
  --include-all-app-icons \
  --enable-on-demand-resources NO \
  --target-device mac \
  --minimum-deployment-target 26.0 \
  --platform macosx < /dev/null

test -s "$output_dir/Assets.car"
echo "macOS layered icon ready: $output_dir/Assets.car"
