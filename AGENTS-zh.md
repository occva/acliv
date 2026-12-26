# 仓库开发指南

本文是根目录 [AGENTS.md](../../AGENTS.md) 的中文对照版，供阅读参考。文中的代码路径均相对于仓库根目录。

## 项目概览

acliv 用于浏览、搜索和继续本地编程助手的历史会话。GPUI 原生桌面端负责 macOS（Apple Silicon），Axum Web 服务提供独立 Web/Docker 部署。各会话来源（Provider）的文件和数据库保存原始会话，SQLite 数据库 `search.db` 保存可供检索的索引。

## 架构与数据流

1. 仓库根目录就是 GPUI 桌面包 `acliv-desktop`（`Cargo.toml`、`src/`、`resources/`）。`src/app.rs` 负责状态/事件并直接调用 `crates/acliv-core`；`src/ui/` 是 GPUI 视图；`src/services/update.rs` 负责 macOS 更新器。`web/frontend/` 是仅用于 Web 的 Svelte 前端（`src/App.svelte`、`src/lib/api.ts`），通过 HTTP `/api` 调用 `web/backend/` 的 Axum 路由。新增共用能力时，同步更新 `acliv-core`、GPUI 桌面动作与受身份验证保护的 Web 路由。只有桌面端支持启动终端。
2. Cargo 工作区包含根 `acliv-desktop` 包、`crates/acliv-core`（与框架无关的 `paths`、`session_manager`、`search_index`；`desktop` feature 增加 `terminal`、`watcher`）、`crates/acliv-release-tool` 和 `web/backend`（`acliv-web` Axum Web 服务）。
3. 桌面端由 `crates/acliv-core/src/watcher.rs` 批量处理文件系统事件并回调 `src/app.rs`，同时驱动索引增量刷新；Web 端依靠轮询和手动刷新。维护 `search_index/manifest.rs` 时，确保监听目标与轮询指纹覆盖相同的文件。

刷新时，保留本轮未扫描、暂时无法读取或推迟处理的来源所对应的索引记录。只有成功扫描后，才能根据扫描结果判断会话是否已删除。以只读方式访问各来源的数据库。

## 关键目录

- `web/frontend/src/lib/` 包含 API 适配器、工具调用分组、Markdown 渲染和翻译。修改界面文案时同步更新 `i18n/en.ts` 和 `i18n/zh.ts`。
- `src/ui/` 将 GPUI 界面拆为侧栏、会话列表、详情、搜索、设置、清理、会话库、弹窗与 Mermaid Markdown 模块；`src/app.rs` 保存状态和动作；`resources/` 保存 macOS 图标与更新公钥。
- `crates/acliv-core/src/session_manager/providers/` 存放各格式的解析器。Pi 和 OMP 共用 `pi.rs`，各自使用独立的 ID 和根目录。新增来源时，检查 `paths.rs`、扫描和加载的分发逻辑、文件清单及前端来源列表。
- `crates/acliv-core/src/search_index/` 分模块处理数据库结构迁移、索引构建、分词和查询。新增索引字段时，一并检查写入、读取、类型序列化和界面字段映射。
- [docs/readme.md](../readme.md) 汇总设计文档和测试报告。文件名使用小写字母，单词之间用短横线连接。测试报告按实际测试日期放入 `docs/testing/YYYY-MM-DD/`。

## 开发命令

在仓库根目录执行以下命令。

| 任务 | 命令 |
| --- | --- |
| 按锁文件安装前端依赖 | `cd web/frontend && npm ci` |
| 仅启动前端 | `cd web/frontend && npm run dev` |
| 启动 GPUI 桌面端 | `cargo run`（二进制 `target/debug/acliv`） |
| 启动仅限本机访问的 Web 服务（POSIX 环境） | `npm --prefix web/frontend run build && ACLIV_HOST=127.0.0.1 cargo run -p acliv-web` |
| 构建前端 / GPUI / Web / macOS 发布包 | `npm --prefix web/frontend run build`、`cargo build --release`、`cargo build --release -p acliv-web`、`scripts/build-release-macos.sh --version <x.y.z>` |
| 检查 Svelte 和 TypeScript | `cd web/frontend && npx svelte-check` |
| 运行核心测试 | `cargo test --locked -p acliv-core --features desktop` |
| 运行桌面端测试 | `cargo test --locked -p acliv-desktop` |
| 更新器/签名工具测试 | `cargo test --locked -p acliv-desktop services::update::tests`、`cargo test --locked -p acliv-release-tool` |
| 运行 Web 端测试 | `cargo test --locked -p acliv-web` |

`./scripts/check.sh --scope local` 执行 Svelte 诊断以及核心和桌面端 `cargo check`。`push` 在此基础上增加核心和桌面端测试，`release` 再增加 Web 后端编译检查。PowerShell 对应命令为 `./scripts/check.ps1 -Scope local`。修改前端后，另行执行 `npm --prefix web/frontend run build`。

## 代码规范与常用模式

- **格式与命名**。沿用相邻代码的格式。TypeScript 使用严格模式，函数用 `camelCase`，组件用 `PascalCase`。Rust 使用 `rustfmt` 格式化，内部命名采用 `snake_case`，传给前端的数据通过 `#[serde(rename_all = "camelCase")]` 转换字段名。
- **状态管理**。用 `$state` 管理可变的界面状态，`$derived` 计算派生数据，`$effect` 处理副作用。参考 `searchRequestToken` 丢弃过期响应，参考 `messageLoadPromises` 复用尚未完成的读取请求。
- **依赖传递与异步处理**。通过 GPUI 的 `Entity`/`Context` 或 Axum 的 `State<AppState>` 传入运行时依赖。共享逻辑保持独立，不依赖这两个框架。在异步处理函数中，用 `spawn_blocking` 执行同步文件扫描和 SQLite 操作；GPUI 后台任务应避免阻塞渲染路径。
- **错误处理**。Rust 使用 `?` 传播错误，用 `map_err` 补充上下文。桌面命令通常返回 `Result<T, String>`，Web 处理函数使用 `AppError` 和 `ApiResult<T>`。保留 `SearchIndexError::NotFound`，让调用方能区分会话不存在和内部故障。

## 重要文件

- `web/frontend/src/main.ts` 挂载 `App.svelte` 并引入 `src/app.css`；该前端仅服务 Web（`vite build` 输出 `web/frontend/dist/`），开发端口 `1420`。
- `src/main.rs` 是 GPUI 入口；`src/app.rs` 保存 `PrototypeApp`、状态和动作；`src/theme.rs` 映射设计 token；`src/services/update.rs` 负责更新检查、下载、minisign 校验与安装 helper；`src/config.rs` 持久化 `ui-state.json`；`src/platform.rs` 处理原生文件操作。
- `web/backend/src/main.rs` 依赖 `acliv-core`（不启用 `desktop` feature）并服务 `web/frontend/dist`（Docker 中为 `dist`）。修改共享代码时，**同时检查** `Cargo.toml`、`crates/acliv-core/Cargo.toml` 和 `web/backend/Cargo.toml` 的依赖与开关。
- 根 `Cargo.toml` 使用 GPUI Kit 1.1.0 + `mermaid-rs-renderer`；图标和 `updater-pubkey.txt` 位于 `resources/`。QA 开关 `ACLIV_PROTO_DEMO=1` 追加含 Markdown 表格/Mermaid 的演示消息，`ACLIV_PROTO_BULK=5000` 追加压测消息。
- `scripts/build-release-macos.sh` 从 `target/release/acliv` 组装 `ACLIV.app`、用 `acliv-release-tool` 签名更新 `.tar.gz`、生成 `acliv-update.json`；`.github/workflows/release.yml` 是 GPUI macOS 发布流水线；`deploy/` 留在根目录以保持现有安装 URL。

## 运行环境与工具选择

使用 npm、`web/frontend/package-lock.json` 和稳定版 Rust。CI 使用 Node.js 20、Cargo 按锁文件构建；桌面任务运行在 macOS 15 arm64，Web 任务运行在 Linux。Web 服务默认监听 `0.0.0.0:17860` 并启用身份验证。GPUI 打包要求 macOS 15+ Apple Silicon；不依赖 Apple Developer ID 签名，更新包通过 minisign 签名校验。

升级版本时使用 `scripts/sync-version.sh` 或 `scripts/sync-version.ps1`。双语发布说明放在 `docs/releases/v<version>.md`。发布脚本会推送提交和标签，仅在明确要求发布时执行。

## 测试与质量保障

Rust 测试与被测代码放在一起，写在 `#[cfg(test)]` 模块中。使用临时测试数据，结束后恢复环境变量。参考 `crates/acliv-core/src/search_index/mod.rs` 中的 `SearchFixture`，隔离索引目录和各来源的数据路径。修改进程级环境变量的测试要串行运行。

```sh
cargo test --locked -p acliv-core --features desktop --lib -- \
  search_index::tests:: session_manager::providers:: watcher:: --test-threads=1
```

修改刷新逻辑时，除了核对数量，还要检查消息正文和搜索命中结果。根据改动覆盖写入未完成、等长改写、根目录暂时不可用及恢复等场景。详见 [Provider 回归测试用例](../testing/2026-12-23/provider-optimization-test-report.md)。

项目目前没有前端自动化测试运行器、独立的 lint 脚本或覆盖率门槛。请在目标运行环境验证受影响的界面流程。修改 Web API 时验证登录和受保护的路由，修改原生终端功能时在对应操作系统上测试。交付时说明已执行的检查和未验证的平台。
