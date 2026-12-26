#!/usr/bin/env bash
set -euo pipefail

scope="local"
if [[ "${1:-}" == "--scope" ]]; then
  scope="${2:-}"
elif [[ -n "${1:-}" ]]; then
  scope="$1"
fi
case "$scope" in
  local|push|release) ;;
  *) echo "Usage: $0 [--scope local|push|release]" >&2; exit 2 ;;
esac

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

run_step() {
  local name="$1"
  shift
  echo "==> $name"
  "$@"
}

run_step "svelte-check" bash -c 'cd web/frontend && npx svelte-check'
run_step "cargo check (core)" cargo check -p acliv-core --features desktop
run_step "cargo check (GPUI desktop)" cargo check --locked -p acliv-desktop
run_step "cargo check (release tool)" cargo check -p acliv-release-tool
if [[ "$scope" == "push" || "$scope" == "release" ]]; then
  run_step "cargo test (core)" cargo test -p acliv-core --features desktop
  run_step "cargo test (desktop)" cargo test --locked -p acliv-desktop
fi
if [[ "$scope" == "release" ]]; then
  run_step "cargo check (web)" cargo check -p acliv-web
fi

echo "Check complete: $scope"
