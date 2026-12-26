#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"
expected="${1:-}"

EXPECTED_VERSION="$expected" node <<'NODE'
const fs = require('node:fs');

function readJson(path) {
  return JSON.parse(fs.readFileSync(path, 'utf8'));
}
function cargoManifestVersion(path) {
  const match = fs.readFileSync(path, 'utf8').match(/^version\s*=\s*"([^"]+)"/m);
  if (!match) throw new Error(`Unable to read version from ${path}`);
  return match[1];
}
function cargoLockVersion(path, name) {
  const content = fs.readFileSync(path, 'utf8');
  const escaped = name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const match = content.match(new RegExp(`\\[\\[package\\]\\]\\s+name\\s*=\\s*"${escaped}"\\s+version\\s*=\\s*"([^"]+)"`));
  if (!match) throw new Error(`Unable to read ${name} version from ${path}`);
  return match[1];
}

const packageJson = readJson('web/frontend/package.json');
const packageLock = readJson('web/frontend/package-lock.json');
const versions = new Map([
  ['web/frontend/package.json', packageJson.version],
  ['web/frontend/package-lock.json', packageLock.version],
  ['web/frontend/package-lock.json packages[""]', packageLock.packages?.['']?.version],
  ['Cargo.toml', cargoManifestVersion('Cargo.toml')],
  ['crates/acliv-core/Cargo.toml', cargoManifestVersion('crates/acliv-core/Cargo.toml')],
  ['crates/acliv-release-tool/Cargo.toml', cargoManifestVersion('crates/acliv-release-tool/Cargo.toml')],
  ['web/backend/Cargo.toml', cargoManifestVersion('web/backend/Cargo.toml')],
  ['Cargo.lock (acliv-core)', cargoLockVersion('Cargo.lock', 'acliv-core')],
  ['Cargo.lock (acliv-desktop)', cargoLockVersion('Cargo.lock', 'acliv-desktop')],
  ['Cargo.lock (acliv-release-tool)', cargoLockVersion('Cargo.lock', 'acliv-release-tool')],
  ['Cargo.lock (acliv-web)', cargoLockVersion('Cargo.lock', 'acliv-web')],
]);

const expected = process.env.EXPECTED_VERSION || packageJson.version;
for (const [path, actual] of versions) {
  if (actual !== expected) {
    throw new Error(`Version mismatch in ${path}: expected ${expected}, got ${actual ?? '<missing>'}`);
  }
}
console.log(`Version files aligned: ${expected}`);
NODE
