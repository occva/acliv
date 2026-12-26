# Repository Guidelines

## Project Overview

acliv lets users browse, search and resume local coding-agent conversations. A GPUI native desktop app handles macOS (Apple Silicon), while a Svelte 5 frontend served by the Axum web server handles Web/Docker deployments. Provider files and databases hold the original sessions. SQLite `search.db` stores the searchable index.

## Architecture & Data Flow

1. The repository root is the GPUI desktop app package `acliv-desktop` (`Cargo.toml`, `src/`, `resources/`). `src/app.rs` owns state/actions and calls `crates/acliv-core` directly; `src/ui/` holds the GPUI views; `src/services/update.rs` owns the macOS updater. `web/frontend/` is the Web-only Svelte app (`src/App.svelte`, `src/lib/api.ts`) and calls the Axum `/api` routes in `web/backend/`. For shared operations, update `acliv-core`, the GPUI desktop view/action and the authenticated web route. Terminal launch is desktop-only.
2. The Cargo workspace has the root `acliv-desktop` package, `crates/acliv-core` (framework-independent `paths`, `session_manager`, `search_index`; `desktop` feature adds `terminal` and `watcher`), `crates/acliv-release-tool` (macOS updater signing helper) and `web/backend` (`acliv-web`, Axum web server). `paths.rs` resolves provider roots. `session_manager` dispatches by provider ID and normalizes metadata and messages. `search_index` compares revisions, updates SQLite and serves list, detail and full-text queries.
3. Desktop `crates/acliv-core/src/watcher.rs` batches filesystem events and invokes a callback consumed by `src/app.rs`; it also drives incremental index refresh. Identify affected sessions by `providerId` and `sourcePath`, even for sidecar changes. Web relies on polling and manual refresh. Keep watcher targets and polling fingerprints aligned in `search_index/manifest.rs`.

During refresh, preserve indexed rows for unscanned, unreadable or deferred sources. Only infer deletions after a successful scan. Keep provider databases read-only.

## Key Directories

- `web/frontend/src/lib/` holds API adapters, tool-call grouping, Markdown rendering and translations. Keep `i18n/en.ts` and `i18n/zh.ts` in sync.
- `src/ui/` splits the GPUI shell into sidebar, conversations, detail, search, settings, cleanup, sessions, modals and Mermaid markdown modules; `src/app.rs` holds state and actions; `resources/` holds macOS icons and the updater public key.
- `crates/acliv-core/src/session_manager/providers/` contains format-specific parsers. Pi and OMP share `pi.rs` but use distinct IDs and roots. For new providers, check `paths.rs`, scan/load dispatch, manifests and frontend source lists.
- `crates/acliv-core/src/search_index/` separates schema migrations, indexing, tokenization and queries. For new indexed fields, trace writes, reads, serialized types and UI mapping together.
- [docs/readme.md](docs/readme.md) indexes design notes and reports. Use lowercase kebab-case filenames and put reports under `docs/testing/YYYY-MM-DD/` by test date.

## Development Commands

Run from the repository root.

| Task | Command |
| --- | --- |
| Install locked frontend dependencies | `cd web/frontend && npm ci` |
| Frontend only | `cd web/frontend && npm run dev` |
| Desktop development (GPUI) | `cargo run` (binary `target/debug/acliv`) |
| Web development on loopback (POSIX) | `npm --prefix web/frontend run build && ACLIV_HOST=127.0.0.1 cargo run -p acliv-web` |
| Build frontend, GPUI desktop, web or release bundle | `npm --prefix web/frontend run build`, `cargo build --release`, `cargo build --release -p acliv-web`, `scripts/build-release-macos.sh --version <x.y.z>` |
| Svelte and TypeScript diagnostics | `cd web/frontend && npx svelte-check` |
| Core tests | `cargo test --locked -p acliv-core --features desktop` |
| Desktop tests | `cargo test --locked -p acliv-desktop` |
| Release tool / updater tests | `cargo test --locked -p acliv-release-tool`, `cargo test --locked -p acliv-desktop services::update::tests` |
| Web tests | `cargo test --locked -p acliv-web` |

`./scripts/check.sh --scope local` runs web/frontend Svelte diagnostics plus core, root desktop and release-tool `cargo check`. `push` adds core and desktop tests. `release` also checks the web crate. PowerShell uses `./scripts/check.ps1 -Scope local`. Run `npm --prefix web/frontend run build` separately for frontend changes.

## Code Conventions & Common Patterns

- Match nearby formatting. Use strict TypeScript, `camelCase` functions and `PascalCase` components. Use `rustfmt` and `snake_case` internally, with `#[serde(rename_all = "camelCase")]` for frontend payloads.
- Use `$state` for mutable UI state, `$derived` for computed views and `$effect` for side effects. Follow `searchRequestToken` to discard stale responses and `messageLoadPromises` to share in-flight reads.
- Pass runtime dependencies through GPUI `Entity`/`Context` or Axum `State<AppState>`. Keep shared logic independent of both frameworks. Use `spawn_blocking` for synchronous scans and SQLite work inside async handlers; GPUI background tasks may run blocking scans/downloads off the render path.
- Propagate Rust errors with `?` and contextual `map_err`. Desktop commands typically return `Result<T, String>`. Web handlers use `AppError` and `ApiResult<T>`. Preserve `SearchIndexError::NotFound` so callers can distinguish a missing session from an internal failure.

## Important Files

- `web/frontend/src/main.ts` mounts `App.svelte` and imports `src/app.css`; this frontend is Web-only (`vite build` outputs `web/frontend/dist/`). Vite dev port is `1420`.
- `src/main.rs` is the GPUI entry; `src/app.rs` holds `PrototypeApp`, state and actions; `src/theme.rs` maps design tokens; `src/services/update.rs` handles update checks/download/minisign verification/install helper; `src/config.rs` persists `ui-state.json`; `src/platform.rs` handles native file actions.
- `web/backend/src/main.rs` depends on `acliv-core` without the `desktop` feature and serves `web/frontend/dist` (or `dist` in Docker). Check dependencies and feature flags in `Cargo.toml`, `crates/acliv-core/Cargo.toml` and `web/backend/Cargo.toml` when changing shared code.
- Root `Cargo.toml` uses GPUI Kit 1.1.0 + `mermaid-rs-renderer`; icons and `updater-pubkey.txt` live in `resources/`. QA flags `ACLIV_PROTO_DEMO=1` appends a demo message with Markdown/table/Mermaid, and `ACLIV_PROTO_BULK=5000` appends synthetic stress messages.
- `scripts/build-release-macos.sh` packages `ACLIV.app` from `target/release/acliv`, signs the update `.tar.gz` with `acliv-release-tool`, writes `acliv-update.json`; `.github/workflows/release.yml` is the GPUI macOS release pipeline; `deploy/` stays at root for the existing install URL.

## Runtime/Tooling Preferences

Use npm with `web/frontend/package-lock.json` and stable Rust. CI uses Node.js 20 and locked Cargo builds; the desktop job runs on macOS 15 arm64 and the web job on Linux. The web server defaults to `0.0.0.0:17860` with authentication enabled. GPUI packaging requires macOS 15+ Apple Silicon; no Apple Developer ID signing is assumed (updater artifacts are minisign-signed).

Use `scripts/sync-version.sh` or `scripts/sync-version.ps1` for version bumps. Keep bilingual release notes in `docs/releases/v<version>.md`. Publishing scripts push commits and tags. Run them only when publication is requested.

## Testing & QA

Colocate Rust tests in `#[cfg(test)]` modules. Use temporary fixtures and restore environment overrides. Follow `SearchFixture` in `crates/acliv-core/src/search_index/mod.rs` for isolated index and provider paths. Serialize tests that change process-wide environment variables.

```sh
cargo test --locked -p acliv-core --features desktop --lib -- \
  search_index::tests:: session_manager::providers:: watcher:: --test-threads=1
```

For refresh changes, assert message contents and search hits alongside counts. Cover relevant partial writes, equal-length edits, missing roots and recovery. See the [provider regression cases](docs/testing/2026-12-23/provider-optimization-test-report.md).

There is no frontend test runner, dedicated lint script or coverage threshold. Verify affected UI flows in the target runtime. Exercise login and protected routes for web API changes, and test native terminal behavior on the affected OS. Report what ran and any unverified platforms.
