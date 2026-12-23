# Repository Guidelines

## Project Overview

acliv lets users browse, search and resume local coding-agent conversations. A Svelte 5 frontend serves both the Tauri desktop app and the Axum web server. Provider files and databases hold the original sessions. SQLite `search.db` stores the searchable index.

## Architecture & Data Flow

1. `src/App.svelte` calls `src/lib/api.ts`. Its `BackendAdapter` selects Tauri `invoke` or HTTP `/api` at runtime. For shared operations, update both adapters, register the desktop command in `lib.rs` and add the authenticated web route. Terminal launch is desktop-only.
2. `paths.rs` resolves provider roots. `session_manager` dispatches by provider ID and normalizes metadata and messages. `search_index` compares revisions, updates SQLite and serves list, detail and full-text queries. The UI prefers indexed data when ready and can load messages from source.
3. Desktop `watcher.rs` batches filesystem events and emits `search-index-sync`. Identify affected sessions by `providerId` and `sourcePath`, even for sidecar changes. Web relies on polling and manual refresh. Keep watcher targets and polling fingerprints aligned in `search_index/manifest.rs`.

During refresh, preserve indexed rows for unscanned, unreadable or deferred sources. Only infer deletions after a successful scan. Keep provider databases read-only.

## Key Directories

- `src/lib/` holds API adapters, tool-call grouping, Markdown rendering and translations. Keep `i18n/en.ts` and `i18n/zh.ts` in sync.
- `src-tauri/src/session_manager/providers/` contains format-specific parsers. Pi and OMP share `pi.rs` but use distinct IDs and roots. For new providers, check `paths.rs`, scan/load dispatch, manifests and frontend source lists.
- `src-tauri/src/search_index/` separates schema migrations, indexing, tokenization and queries. For new indexed fields, trace writes, reads, serialized types and UI mapping together.
- [docs/readme.md](docs/readme.md) indexes design notes and reports. Use lowercase kebab-case filenames and put reports under `docs/testing/YYYY-MM-DD/` by test date.

## Development Commands

Run from the repository root.

| Task | Command |
| --- | --- |
| Install locked dependencies | `npm ci` |
| Frontend only | `npm run dev` |
| Desktop development | `npm run tauri -- dev` |
| Web development on loopback (POSIX) | `ACLIV_HOST=127.0.0.1 npm run web:start` |
| Build frontend, desktop or web | `npm run build`, `npm run tauri -- build --no-bundle`, `npm run web:build` |
| Svelte and TypeScript diagnostics | `npx svelte-check` |
| Desktop tests | `cargo test --locked --manifest-path src-tauri/Cargo.toml` |
| Web tests | `cargo test --locked --manifest-path src-tauri/web/Cargo.toml` |

`./scripts/check.sh --scope local` runs Svelte diagnostics and desktop `cargo check`. `push` adds desktop tests. `release` also checks the web crate. PowerShell uses `./scripts/check.ps1 -Scope local`. Run `npm run build` separately for frontend changes.

## Code Conventions & Common Patterns

- Match nearby formatting. Use strict TypeScript, `camelCase` functions and `PascalCase` components. Use `rustfmt` and `snake_case` internally, with `#[serde(rename_all = "camelCase")]` for frontend payloads.
- Use `$state` for mutable UI state, `$derived` for computed views and `$effect` for side effects. Follow `searchRequestToken` to discard stale responses and `messageLoadPromises` to share in-flight reads.
- Pass runtime dependencies through Tauri command parameters or Axum `State<AppState>`. Keep shared logic independent of both frameworks. Use `spawn_blocking` for synchronous scans and SQLite work inside async handlers.
- Propagate Rust errors with `?` and contextual `map_err`. Desktop commands typically return `Result<T, String>`. Web handlers use `AppError` and `ApiResult<T>`. Preserve `SearchIndexError::NotFound` so callers can distinguish a missing session from an internal failure.

## Important Files

- `src/main.ts` mounts `App.svelte` and imports `src/app.css`. `vite.config.ts` and `src-tauri/tauri.conf.json` must agree on dev port `1420` and frontend output `dist/`.
- `src-tauri/src/main.rs` calls `app_lib::run()` in `src-tauri/src/lib.rs`. Command handlers live in `src-tauri/src/cmd.rs`.
- `src-tauri/web/src/main.rs` imports shared Rust modules via `#[path]`. Check dependencies and feature flags in **both** `src-tauri/Cargo.toml` and `src-tauri/web/Cargo.toml` when changing shared code.

## Runtime/Tooling Preferences

Use npm with `package-lock.json` and stable Rust. CI uses Node.js 20 and locked Cargo builds. See `.github/workflows/ci.yml` for Linux desktop prerequisites. Tauri starts Vite automatically. The web server defaults to `0.0.0.0:17860` with authentication enabled.

Use `scripts/sync-version.sh` or `scripts/sync-version.ps1` for version bumps. Keep bilingual release notes in `docs/releases/v<version>.md`. Publishing scripts push commits and tags. Run them only when publication is requested.

## Testing & QA

Colocate Rust tests in `#[cfg(test)]` modules. Use temporary fixtures and restore environment overrides. Follow `SearchFixture` in `src-tauri/src/search_index/mod.rs` for isolated index and provider paths. Serialize tests that change process-wide environment variables.

```sh
cargo test --locked --manifest-path src-tauri/Cargo.toml --lib -- \
  search_index::tests:: session_manager::providers:: watcher:: --test-threads=1
```

For refresh changes, assert message contents and search hits alongside counts. Cover relevant partial writes, equal-length edits, missing roots and recovery. See the [provider regression cases](docs/testing/2026-12-23/provider-optimization-test-report.md).

There is no frontend test runner, dedicated lint script or coverage threshold. Verify affected UI flows in the target runtime. Exercise login and protected routes for web API changes, and test native terminal behavior on the affected OS. Report what ran and any unverified platforms.
