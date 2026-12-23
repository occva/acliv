# 仓库开发指南

本文是根目录 [AGENTS.md](../../AGENTS.md) 的中文对照版，供阅读参考。文中的代码路径均相对于仓库根目录。

## 项目概览

acliv 用于浏览、搜索和继续本地编程助手的历史会话。Tauri 桌面端和 Axum Web 服务共用一套 Svelte 5 前端。各会话来源（Provider）的文件和数据库保存原始会话，SQLite 数据库 `search.db` 保存可供检索的索引。

## 架构与数据流

1. `src/App.svelte` 调用 `src/lib/api.ts`。`BackendAdapter` 根据运行环境选择 Tauri 的 `invoke` 或 HTTP `/api`。新增两端共用的功能时，需要同时更新两个适配器，在 `lib.rs` 注册桌面命令，并在 Web 端添加受身份验证保护的路由。只有桌面端支持启动终端。
2. `paths.rs` 解析各来源的根目录。`session_manager` 根据来源 ID 选择对应的解析器，将会话元数据和消息转换为统一格式。`search_index` 比较版本指纹、更新 SQLite 索引，并提供列表、详情和全文搜索。索引就绪后，界面优先读取索引，也可以从原始来源加载消息。
3. 桌面端的 `watcher.rs` 批量处理文件系统事件并发送 `search-index-sync` 通知。即使只改了标题等辅助文件，也要用 `providerId` 和 `sourcePath` 标明受影响的会话。Web 端依靠轮询和手动刷新。维护 `search_index/manifest.rs` 时，确保监听目标与轮询指纹覆盖相同的文件。

刷新时，保留本轮未扫描、暂时无法读取或推迟处理的来源所对应的索引记录。只有成功扫描后，才能根据扫描结果判断会话是否已删除。以只读方式访问各来源的数据库。

## 关键目录

- `src/lib/` 包含 API 适配器、工具调用分组、Markdown 渲染和翻译。修改界面文案时同步更新 `i18n/en.ts` 和 `i18n/zh.ts`。
- `src-tauri/src/session_manager/providers/` 存放各格式的解析器。Pi 和 OMP 共用 `pi.rs`，各自使用独立的 ID 和根目录。新增来源时，检查 `paths.rs`、扫描和加载的分发逻辑、文件清单及前端来源列表。
- `src-tauri/src/search_index/` 分模块处理数据库结构迁移、索引构建、分词和查询。新增索引字段时，一并检查写入、读取、类型序列化和界面字段映射。
- [docs/readme.md](../readme.md) 汇总设计文档和测试报告。文件名使用小写字母，单词之间用短横线连接。测试报告按实际测试日期放入 `docs/testing/YYYY-MM-DD/`。

## 开发命令

在仓库根目录执行以下命令。

| 任务 | 命令 |
| --- | --- |
| 按锁文件安装依赖 | `npm ci` |
| 仅启动前端 | `npm run dev` |
| 启动桌面端开发环境 | `npm run tauri -- dev` |
| 启动仅限本机访问的 Web 服务（POSIX 环境） | `ACLIV_HOST=127.0.0.1 npm run web:start` |
| 构建前端 | `npm run build` |
| 构建桌面端可执行文件，跳过安装包 | `npm run tauri -- build --no-bundle` |
| 构建 Web 版 | `npm run web:build` |
| 检查 Svelte 和 TypeScript | `npx svelte-check` |
| 运行桌面端测试 | `cargo test --locked --manifest-path src-tauri/Cargo.toml` |
| 运行 Web 端测试 | `cargo test --locked --manifest-path src-tauri/web/Cargo.toml` |

`./scripts/check.sh --scope local` 执行 Svelte 诊断和桌面端 `cargo check`。`push` 在此基础上增加桌面端测试，`release` 再增加 Web 后端编译检查。PowerShell 对应命令为 `./scripts/check.ps1 -Scope local`。修改前端后，另行执行 `npm run build`。

## 代码规范与常用模式

- **格式与命名**。沿用相邻代码的格式。TypeScript 使用严格模式，函数用 `camelCase`，组件用 `PascalCase`。Rust 使用 `rustfmt` 格式化，内部命名采用 `snake_case`，传给前端的数据通过 `#[serde(rename_all = "camelCase")]` 转换字段名。
- **状态管理**。用 `$state` 管理可变的界面状态，`$derived` 计算派生数据，`$effect` 处理副作用。参考 `searchRequestToken` 丢弃过期响应，参考 `messageLoadPromises` 复用尚未完成的读取请求。
- **依赖传递与异步处理**。通过 Tauri 命令参数或 Axum 的 `State<AppState>` 传入运行时依赖。共享逻辑保持独立，不依赖这两个框架。在异步处理函数中，用 `spawn_blocking` 执行同步文件扫描和 SQLite 操作。
- **错误处理**。Rust 使用 `?` 传播错误，用 `map_err` 补充上下文。桌面命令通常返回 `Result<T, String>`，Web 处理函数使用 `AppError` 和 `ApiResult<T>`。保留 `SearchIndexError::NotFound`，让调用方能区分会话不存在和内部故障。

## 重要文件

- `src/main.ts` 挂载 `App.svelte` 并引入 `src/app.css`。`vite.config.ts` 和 `src-tauri/tauri.conf.json` 中的开发端口 `1420` 和前端产物目录 `dist/` 要保持一致。
- `src-tauri/src/main.rs` 调用 `src-tauri/src/lib.rs` 中的 `app_lib::run()`。桌面命令处理函数位于 `src-tauri/src/cmd.rs`。
- `src-tauri/web/src/main.rs` 通过 `#[path]` 引入共享 Rust 模块。修改共享代码时，**同时检查** `src-tauri/Cargo.toml` 和 `src-tauri/web/Cargo.toml` 中的依赖和功能开关。

## 运行环境与工具选择

使用 npm、`package-lock.json` 和稳定版 Rust。持续集成（CI）使用 Node.js 20，Cargo 按锁文件构建。Linux 桌面端所需的系统依赖见 `.github/workflows/ci.yml`。Tauri 会自动启动 Vite。Web 服务默认监听 `0.0.0.0:17860`，并启用身份验证。

升级版本时使用 `scripts/sync-version.sh` 或 `scripts/sync-version.ps1`。双语发布说明放在 `docs/releases/v<version>.md`。发布脚本会推送提交和标签，仅在明确要求发布时执行。

## 测试与质量保障

Rust 测试与被测代码放在一起，写在 `#[cfg(test)]` 模块中。使用临时测试数据，结束后恢复环境变量。参考 `src-tauri/src/search_index/mod.rs` 中的 `SearchFixture`，隔离索引目录和各来源的数据路径。修改进程级环境变量的测试要串行运行。

```sh
cargo test --locked --manifest-path src-tauri/Cargo.toml --lib -- \
  search_index::tests:: session_manager::providers:: watcher:: --test-threads=1
```

修改刷新逻辑时，除了核对数量，还要检查消息正文和搜索命中结果。根据改动覆盖写入未完成、等长改写、根目录暂时不可用及恢复等场景。详见 [Provider 回归测试用例](../testing/2026-12-23/provider-optimization-test-report.md)。

项目目前没有前端自动化测试运行器、独立的 lint 脚本或覆盖率门槛。请在目标运行环境验证受影响的界面流程。修改 Web API 时验证登录和受保护的路由，修改原生终端功能时在对应操作系统上测试。交付时说明已执行的检查和未验证的平台。
