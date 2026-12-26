#!/usr/bin/env bash
set -euo pipefail

version=""
notes=""
output_dir=""
allow_dirty=0
skip_sign=0
skip_dmg=0
binary_path=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --version) version="${2:-}"; shift 2 ;;
    --notes-file) notes="${2:-}"; shift 2 ;;
    --output-dir) output_dir="${2:?--output-dir requires a directory}"; shift 2 ;;
    --allow-dirty) allow_dirty=1; shift ;;
    --skip-sign) skip_sign=1; shift ;;
    --skip-dmg) skip_dmg=1; shift ;;
    --binary) binary_path="${2:-}"; shift 2 ;;
    -h|--help)
      echo "Usage: $0 --version <x.y.z> [--notes-file <path>] [--output-dir <dir>] [--allow-dirty] [--skip-sign] [--skip-dmg] [--binary <path>]"
      exit 0
      ;;
    *) echo "Unknown argument: $1" >&2; exit 2 ;;
  esac
done
if [[ -z "$version" ]]; then
  echo "--version is required" >&2
  exit 2
fi
version="${version#v}"
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z.-]+)?$ ]]; then
  echo "Invalid version: $version" >&2
  exit 2
fi
if [[ "$(uname -s)" != "Darwin" || "$(uname -m)" != "arm64" ]]; then
  echo "GPUI release packaging requires macOS on Apple Silicon." >&2
  exit 1
fi

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
cd "$repo_root"

if [[ "$allow_dirty" -ne 1 && -n "$(git status --porcelain)" ]]; then
  echo "Worktree is not clean. Commit or stash changes, or use --allow-dirty." >&2
  exit 1
fi

./scripts/assert-version.sh "$version"

if [[ -z "$notes" && -f "docs/releases/v$version.md" ]]; then
  notes="docs/releases/v$version.md"
fi
if [[ -n "$notes" ]]; then
  "$repo_root/scripts/assert-release-notes.sh" "$notes"
  [[ "$notes" == /* ]] || notes="$repo_root/$notes"
fi

out_abs="${output_dir:-release/v$version}"
[[ "$out_abs" == /* ]] || out_abs="$repo_root/$out_abs"
# macOS exposes its temporary directories through these system symlinks.
case "$out_abs" in
  /tmp/*) [[ ! -L /tmp ]] || out_abs="/private$out_abs" ;;
  /var/*) [[ ! -L /var ]] || out_abs="/private$out_abs" ;;
esac
ancestor="$out_abs"
while [[ -n "$ancestor" ]]; do
  if [[ -L "$ancestor" || "${ancestor##*/}" == .. ]]; then
    echo "Unsafe output directory component: $ancestor" >&2
    exit 1
  fi
  ancestor="${ancestor%/*}"
done
mkdir -p "$out_abs"
cd -P "$out_abs"
out_abs="$PWD"
if [[ "$out_abs" == / || "$out_abs" == "$repo_root" || "$out_abs" == "$HOME" ]]; then
  echo "Unsafe output directory: $out_abs" >&2
  exit 1
fi

# Only replace an intact set of files produced by this script for this version.
# Check again after the build so newly added files cannot be overwritten.
release_output() {
  node - "$version" "${1:-}" <<'NODE'
const fs = require('node:fs');
const [version, work] = process.argv.slice(2);
const marker = `.acliv-release-v${version}`;
const base = `acliv-v${version}-macos-arm64`;
const allowed = new Set([`${base}.app.tar.gz`, `${base}.app.tar.gz.sig`, `${base}.dmg`,
  'acliv-update.json', `release-notes-v${version}.md`]);
function refuse() {
  console.error(`Refusing to overwrite unrelated or modified files in ${process.cwd()}. Choose an empty output directory.`);
  process.exit(1);
}
function snapshot(names) {
  return JSON.stringify(names.sort().map(name => {
    const stat = fs.lstatSync(name);
    if (!allowed.has(name) || !stat.isFile()) refuse();
    return [name, stat.ino, stat.size, stat.mtimeMs];
  }));
}
const existing = fs.readdirSync('.').filter(name => name !== work);
const previous = existing.filter(name => name !== marker);
if (existing.length && (!existing.includes(marker) || !fs.lstatSync(marker).isFile() ||
    fs.readFileSync(marker, 'utf8') !== snapshot(previous))) refuse();
if (work) {
  const fresh = fs.readdirSync(`${work}/artifacts`);
  for (const name of fresh) fs.renameSync(`${work}/artifacts/${name}`, name);
  for (const name of previous) if (!fresh.includes(name)) fs.unlinkSync(name);
  fs.writeFileSync(`${work}/${marker}`, snapshot(fresh));
  fs.renameSync(`${work}/${marker}`, marker);
}
NODE
}
release_output

if [[ "$skip_sign" -ne 1 && -z "${ACLIV_SIGNING_PRIVATE_KEY:-}" ]]; then
  key_path="${ACLIV_SIGNING_PRIVATE_KEY_PATH:-$HOME/.acliv/updater.key}"
  [[ "$key_path" == /* ]] || key_path="$repo_root/$key_path"
  if [[ -f "$key_path" ]]; then
    export ACLIV_SIGNING_PRIVATE_KEY="$(<"$key_path")"
    echo "Using local release signing key: $key_path"
  else
    echo "ACLIV_SIGNING_PRIVATE_KEY is required (or pass --skip-sign)." >&2
    exit 1
  fi
fi

if [[ -z "$binary_path" ]]; then
  echo "Building acliv-desktop $version (release)..."
  (cd "$repo_root" && cargo build --locked --release -p acliv-desktop)
  binary_path="$repo_root/target/release/acliv"
else
  if [[ "$binary_path" != /* ]]; then
    binary_path="$repo_root/$binary_path"
  fi
  test -x "$binary_path" || { echo "Binary is not executable: $binary_path" >&2; exit 1; }
fi

work_dir="$(mktemp -d .acliv-build.XXXXXXXX)"
trap 'rm -rf "$work_dir"' EXIT
stage="$work_dir/stage"
artifacts="$work_dir/artifacts"
app="$stage/ACLIV.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$artifacts"

cp "$binary_path" "$app/Contents/MacOS/acliv"
chmod 755 "$app/Contents/MacOS/acliv"
cp "$repo_root/resources/icons/icon.icns" "$app/Contents/Resources/icon.icns"
cp "$repo_root/resources/icons/icon.png" "$app/Contents/Resources/icon.png"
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

tar_name="acliv-v${version}-macos-arm64.app.tar.gz"
tar_path="$artifacts/$tar_name"
COPYFILE_DISABLE=1 tar -czf "$tar_path" -C "$stage" ACLIV.app

if [[ "$skip_dmg" -ne 1 && -x /usr/bin/hdiutil ]]; then
  hdiutil create -volname "ACLIV" -srcfolder "$stage" -ov -format UDZO "$artifacts/acliv-v${version}-macos-arm64.dmg" >/dev/null
fi

if [[ "$skip_sign" -ne 1 ]]; then
  (cd "$repo_root" && cargo run --locked --release -p acliv-release-tool -- sign "$out_abs/$tar_path" "$out_abs/$tar_path.sig")
fi

if [[ -n "$notes" ]]; then
  cp "$notes" "$artifacts/release-notes-v${version}.md"
fi

if [[ "$skip_sign" -ne 1 ]]; then
  feed_args=(
    --version "$version"
    --artifact "$tar_path"
    --signature "$tar_path.sig"
    --url "https://github.com/occva/acliv/releases/download/v${version}/${tar_name}"
    --output "$artifacts/acliv-update.json"
    --min-os 15.0
  )
  if [[ -n "$notes" ]]; then
    feed_args+=(--notes-file "$notes")
  fi
  node "$repo_root/scripts/build-gpui-update-feed.mjs" "${feed_args[@]}"
else
  echo "Skipping acliv-update.json because --skip-sign was passed."
fi

release_output "$work_dir"
echo "GPUI release artifacts ready: $out_abs"
ls -lh "$out_abs"
