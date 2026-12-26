---
name: acliv-release-automation
description: Run the ACLIV release workflow for this repository. Use this skill whenever the user wants to prepare, verify, rehearse, build, tag, or publish a GPUI macOS desktop release, including release requests in English or Chinese, phrases like release, publish, GitHub Release, version bump, packaging, rehearsal, 1.0.30, updater feed, or run the release scripts. This skill is project-specific and should be used instead of generic release advice whenever the task targets this repository.
---

# ACLIV Release Automation

Use only at the repository root containing:

- root `Cargo.toml` package `acliv-desktop` plus workspace members `crates/acliv-core`, `crates/acliv-release-tool`, `web/backend`
- `scripts/check.sh`, `scripts/sync-version.sh`, `scripts/assert-version.sh`
- `scripts/build-release-macos.sh`, `scripts/build-gpui-update-feed.mjs`
- `web/frontend/` (Svelte package) and `web/backend/` (Axum)
- `.github/workflows/release.yml`, `.github/workflows/docker-release.yml`, `.github/workflows/ci.yml`
- `scripts/publish-release.sh`

The Tauri desktop shell and Tauri build scripts have been removed. Web deployment remains Docker/Axum with the Svelte frontend in `web/frontend/`.

## Goal

Drive the real GPUI macOS release flow without drifting from repo scripts. Releases currently target **macOS 15+ Apple Silicon only**; Windows functionality is not packaged.

Default sequence:

1. Determine target version (`x.y.z`) and tag (`vx.y.z`).
2. Draft bilingual user-facing release notes in `docs/releases/v<version>.md` (run `scripts/assert-release-notes.sh` to validate); ask the user to confirm them.
3. Run checks and tests:
   - `./scripts/check.sh --scope push`
   - `cargo test --locked -p acliv-desktop`
   - `cargo test --locked -p acliv-core --features desktop -- --test-threads=1`
   - `cargo test --locked -p acliv-web`
   - `cargo test --locked -p acliv-release-tool`
4. Bump versions with `./scripts/sync-version.sh <x.y.z>` (updates package/lock, all workspace manifests and root `Cargo.lock`).
5. Commit the version bump and confirmed notes on `master`.
6. Publish from `master` with a clean worktree: `./scripts/publish-release.sh --version <x.y.z>`. It validates versions/notes and pushes the commit and `v<x.y.z>` tag atomically.
   - `.github/workflows/release.yml` builds on `macos-15` arm64, uploads the GitHub Release assets and publishes the GitHub Release.
   - `.github/workflows/docker-release.yml` builds both architectures and publishes `ghcr.io/occva/acliv:<version>`, `:v<version>`, `:sha-<7>`; the newest release tag also moves `:latest` and `:stable`. Older tags never move `latest`/`stable`.
   - Manual fallback: run `release.yml` (`workflow_dispatch`) with `tag` and `publish`; backfill an existing image with `docker-release.yml` and the `version` input (adds only version tags). Pass `push=false` on a dispatch for a build-only multimodal validation.

## Artifacts produced by the release flow

`scripts/build-release-macos.sh --version <x.y.z> --notes-file docs/releases/v<x.y.z>.md --output-dir release/v<x.y.z>`:

- builds `cargo build --locked --release -p acliv-desktop` (root package; binary `target/release/acliv`)
- assembles `ACLIV.app` (`CFBundleIdentifier=com.aicli.historyviewer`, `LSMinimumSystemVersion=15.0`, icons from `resources/icons`)
- creates `acliv-v<x.y.z>-macos-arm64.app.tar.gz`
- creates the DMG via `hdiutil` when available
- signs the update tarball with `crates/acliv-release-tool` (`ACLIV_SIGNING_PRIVATE_KEY`), producing `acliv-v<x.y.z>-macos-arm64.app.tar.gz.sig`
- writes `acliv-update.json` via `scripts/build-gpui-update-feed.mjs` (targets `darwin-aarch64`, `min_os=15.0`, URL under `https://github.com/occva/acliv/releases/download/v<x.y.z>/`)

`docker-release.yml` publishes the Web image `ghcr.io/occva/acliv` (amd64 + arm64) for the same commit. A `master` push without a release tag publishes `sha-<7>` and `latest`; a `v*` tag push publishes the versioned tags. When a commit is pushed with its tag, the branch run skips itself so the tag run is the only release publisher.

Do **not** generate or upload a Tauri `latest.json`: old Tauri desktop releases are intentionally not migrated. The GPUI updater reads `acliv-update.json`.

For a local packaging rehearsal without signing or a release build:

```bash
./scripts/build-release-macos.sh --version <x.y.z> --skip-sign --skip-dmg --allow-dirty --binary target/debug/acliv-desktop
```

## Updater details

- Updater code: `src/services/update.rs`; About panel UI in `src/ui/settings.rs`; app state in `src/app.rs`.
- Feed URL default: `https://github.com/occva/acliv/releases/latest/download/acliv-update.json` (debug may override `ACLIV_UPDATE_FEED_URL`, including localhost).
- Public key: `resources/updater-pubkey.txt` (base64 minisign public key; only the public key is committed).
- Signing requires `ACLIV_SIGNING_PRIVATE_KEY` (base64 minisign secret key) and optional `ACLIV_SIGNING_PRIVATE_KEY_PASSWORD`.
- No Apple Developer ID signing/notarization is assumed; update authenticity relies on minisign Ed25519 verification plus SHA-256.
- Never print private keys or passwords.

## Rules

- Do not publish or push tags unless the user explicitly asks.
- Do not run `release.yml` or `docker-release.yml` dispatches that push images unless the user explicitly asks.
- Do not create Windows installers or Tauri artifacts.
- Do not re-tag an older version to move `latest` or `stable`; use the `version` input on `docker-release.yml` for backfills.
- Keep `docs/releases/v<version>.md` bilingual and user-facing; `scripts/assert-release-notes.sh` enforces required sections.
- Mention unverified platforms/checks explicitly in the final report.
