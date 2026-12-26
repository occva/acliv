#!/usr/bin/env bash
# 构建并启动 macOS 开发用 ACLIV.app。与正式打包一致，从 bundle 启动以取得
# 正确的应用图标、名称和 Dock/Finder 身份；直接 `cargo run` 丢失 bundle 图标
# （仅靠运行时 AppKit 兜底设置 Dock 图标）。
set -euo pipefail

cd "$(dirname "$0")/.."

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "macOS only" >&2
  exit 1
fi

release=0
for arg in "$@"; do
  case "$arg" in
    --release) release=1 ;;
    -h|--help)
      echo "Usage: $0 [--release]"
      echo "Set ACLIV_DEV_NO_OPEN=1 to build the bundle without opening it."
      exit 0
      ;;
    *) echo "Unknown argument: $arg" >&2; exit 2 ;;
  esac
done

cargo_args=(--locked -p acliv-desktop)
profile="debug"
if [[ "$release" -eq 1 ]]; then
  cargo_args+=(--release)
  profile="release"
fi
cargo build "${cargo_args[@]}"

binary="target/$profile/acliv"
bundle_root="target/acliv-dev-$profile"
app="$bundle_root/ACLIV.app"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
test -n "$version"

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$binary" "$app/Contents/MacOS/acliv"
chmod 755 "$app/Contents/MacOS/acliv"
cp resources/icons/icon.icns "$app/Contents/Resources/icon.icns"
cp resources/icons/icon.png "$app/Contents/Resources/icon.png"
printf 'APPL????' > "$app/Contents/PkgInfo"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>zh_CN</string>
  <key>CFBundleDisplayName</key>
  <string>ACLIV</string>
  <key>CFBundleExecutable</key>
  <string>acliv</string>
  <key>CFBundleIconFile</key>
  <string>icon.icns</string>
  <key>CFBundleIdentifier</key>
  <string>com.aicli.historyviewer</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>ACLIV</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${version}</string>
  <key>CFBundleVersion</key>
  <string>${version}</string>
  <key>LSApplicationCategoryType</key>
  <string>public.app-category.productivity</string>
  <key>LSMinimumSystemVersion</key>
  <string>15.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
PLIST

xattr -cr "$app" 2>/dev/null || true
if command -v codesign >/dev/null 2>&1; then
  codesign --force --sign - "$app" >/dev/null
  codesign --verify --strict "$app"
fi

echo "$app"
if [[ "${ACLIV_DEV_NO_OPEN:-0}" != "1" ]]; then
  open -n "$app"
fi
