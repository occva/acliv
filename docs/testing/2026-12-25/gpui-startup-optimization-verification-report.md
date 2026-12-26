# GPUI 桌面端首屏加载优化正式验证报告

> 后续复查（2026-12-25）：本文正式矩阵运行时机器处于电池供电且 `lowpowermode=1`，17:17:59 后才切到 AC / `lowpowermode=0`。AC 下的逐层实验显示同一正式实现暖索引首屏约 290 ms；本文的 546 ms 基线应视为电池低电量模式下的结果，详见 [GPUI 桌面端逐层启动成本实验报告](gpui-startup-layer-benchmark-report.md)。

2026-12-25 · macOS Apple Silicon

对应方案：[GPUI 桌面端首屏加载优化方案](../../development/gpui-startup-optimization-plan.md)

## 1. 结论

本轮按方案 §6 使用 Release 构建、隔离的应用数据/索引/来源副本和外部启动器完成正式采样，共完成 182 次索引场景启动（含 120 次六来源暖索引、20 次新复制索引、40 次持续写入、1 次其他来源离线）及无索引首次导入验证。

- **功能与正确性通过**：所有 182 次索引场景启动均成功呈现卡片，并点击正确会话（匿名会话标识与索引预期一致），详情页正常打开；无索引首次导入也点击验证通过。暖索引 120 次启动中，**120/120 次 `sync_started` 为 0**，即后台指纹检查确认无变化后未触发任何全量扫描。
- **首屏性能目标未通过**：暖索引场景外部观测首屏卡片 P50 **546.3 ms** / P95 **614.2 ms**，高于 300 ms / 400 ms 目标；持续写入场景 P95 **616.4–707.5 ms**，高于 500 ms 目标；新复制索引首次打开 P95 **614.3 ms**，高于 500 ms 目标。失败项均为耗时目标，不是功能失败。
- **点击到详情**：暖索引场景点击到详情可见 P50/P95 因来源会话大小不同分别为 92–451 ms / 116–468 ms；内部点击到详情渲染就绪 P50 12–487 ms / P95 32–505 ms。终端图标发现已移出详情阻塞路径。
- **无索引首次导入**：当前来源首批卡片 **1.57 s** 可见，全量索引完成 **36.77 s**（789 会话 / 313,096 消息），不再等待完整消息解析后才显示首批会话。
- **验证期间修复的问题**：
  1. `source_manifests` 包含了 SQLite `-shm` 临时文件，读库会更新其 mtime，导致每次启动都误判有变化并后台重扫 789 会话；已从指纹和 watcher 事件归属中排除 `-shm`，修复后 120 次暖启动均未触发刷新。
  2. 首次点击详情时同步执行 `terminal::targets()` 会启动 AppleScript 提取终端图标（约 650 ms），已改为后台发现目标并延迟加载图标，点击到详情就绪从约 680 ms 降至 37–56 ms（OMP 样本）。
  3. 无索引回退原先通过单来源 `refresh_index_for_provider` 解析全部消息后才首批展示（OMP 实测 13.96 s）；已改为先做单来源元数据扫描首批展示，再后台建全量索引（实测 1.57 s）。

## 2. 环境与数据

| 项目 | 值 |
| --- | --- |
| 机器 | Apple M5（10 核），16 GiB，arm64 |
| 系统 | macOS 27.2.1（26B131） |
| 构建 | `cargo build --release --locked -p acliv-desktop`，`target/release/acliv` 46 MB |
| 测量构建 SHA-256 | `486f96bf90200ed9ec998e240bc3187fa321d36c21561402056a84b1e011c2ae`（暖/冷/写入矩阵）；无索引回退修改后复测构建 `db129e66959233e8c20e4b46…` |
| 窗口 | 1200 × 801 pt，居中，屏幕 1710 × 1112 pt @2x |
| 桌面状态 | 已登录且未锁屏；测试期间用 `caffeinate -d -i -u` 保持显示常亮 |

隔离数据：

- 索引：`/tmp/acliv-formal/pristine2/search.db`，665 MB；789 条会话记录（其中 782 条 `message_count > 0`），313,096 条消息。
- 来源副本：`/tmp/acliv-formal/providers/`，4.8 GB，使用 APFS `cp -cR` 克隆；索引由副本数据重新构建，`source_path` 与副本路径一致。
- 应用数据：每次启动使用全新的 `ACLIV_APP_DATA_DIR`，仅写入对应的 `ui-state.json`（来源、项目、主题等）；索引目录通过 `ACLIV_INDEX_DIR` 隔离。
- 来源分布（可见会话）：

| 来源 | 可见会话 | 项目 | 消息 | 目标项目（会话 / 消息） |
| --- | ---: | ---: | ---: | --- |
| claude | 44 | 9 | 17,454 | `/Users/lhg/IdeaProjects/mcp-chat-hfform`（11 / 9,469） |
| codex | 441 | 33 | 121,946 | `/Users/lhg/IdeaProjects/hz-mcp-chat`（90 / 28,414） |
| omp | 224 | 31 | 165,365 | `/Users/lhg/code/Periodic`（39 / 38,272） |
| pi | 49 | 17 | 4,664 | `/Users/lhg/IdeaProjects/hz-mcp-chat`（10 / 881） |
| dsh | 1 | 1 | 243 | `/Users/lhg/code/Periodic`（1 / 243） |
| zcode | 23 | 3 | 3,424 | `/Users/lhg/IdeaProjects/mcp-chat-hfform`（14 / 2,858） |

fixture 中 Gemini CLI、OpenClaw、OpenCode、Hermes 没有会话数据；其启动路径未做真实大数据覆盖，仅包含在本轮 `cargo test` 回归中。

## 3. 测量方法

外部启动器（`/tmp/acliv-formal/harness2`）为每次启动执行：

1. 启动前预热 ScreenCaptureKit 并记录卡片区域基线帧；用独立单调时钟记录外部 `t0`，随后 `Process` 启动 `target/release/acliv`，带全套 `ACLIV_*` 隔离环境变量。
2. 使用 ScreenCaptureKit `SCStream` 以 60 Hz 持续捕获窗口内首张卡片区域（x=556, y=159, 520 × 125 pt），用帧的 presentation timestamp 计时：
   - `window_visible_ms`：首次捕获到应用浅色窗口表面且与基线帧变化 > 3%；
   - `card_visible_ms`：首次同时满足卡片文本像素阈值（浅色背景 > 72%、深色文字像素 ≥ 100 且 < 25%）并与基线变化 > 3%。
   - 本轮所有索引场景中两者相同，即首个可见应用帧已直接包含真实会话卡片，没有观察到“加载中/暂无会话”空白帧。
3. 卡片可见后立即用 `CGEvent` 点击第一张卡片（窗口内容区相对坐标 x=200, y=65 pt），等待并验证：
   - 运行日志出现 `session_selected sample=<FNV>`，与 fixture 预期会话的 FNV-1a 标识一致；
   - 运行日志出现 `first_detail_render_ready`，且详情区域画面相对点击前发生 >4% 像素变化；
   - 记录外部 `click_sent_ms`、`detail_visible_ms` 以及内部 `conversation_click`、`session_selected`、`detail_messages_ready`、`first_detail_render_ready`。
4. 随后终止进程并确认退出，下一次启动重新使用新的应用数据目录。每场景保留全部样本及首次样本。

内部时钟：`ACLIV_PERF_LOG` 记录 `mark_main_start`、`snapshot_query_started/done`、`list_committed`、`first_list_render_ready`、`first_conversation_card_built`、`next_frame_ready`、`index_ready`、`sync_started/completed` 等；`next_frame_ready` 由首次 `on_next_frame` 回调记录，仅作内部参照，验收以 ScreenCaptureKit 画面时间为准。

采样约定：每源暖索引 20 次（6 × 20 = 120），冷索引副本 20 次，其他来源写入 20 次，当前来源写入 20 次；P50 使用中位数，P95 使用最近秩法（20 样本取第 19 个排序值）。

## 4. 验收结果对照

| 方案第 1 节场景 | 目标 | 本轮结果 | 结论 |
| --- | --- | --- | --- |
| 已有可读索引，应用完全退出后重开（watcher 开启） | P50 ≤ 300 ms，P95 ≤ 400 ms | P50 **546.3 ms**，P95 **614.2 ms**，最大 676.5 ms（120 次，0 失败） | **不通过** |
| 已有可读索引，其他来源正在写入 | P95 ≤ 500 ms | P95 **616.4 ms**（20 次，0 失败） | **不通过** |
| 已有可读索引，当前来源正在写入 | P95 ≤ 500 ms | P95 **707.5 ms**（20 次，0 失败） | **不通过** |
| 新复制的同版本索引首次打开 | P95 ≤ 500 ms | P95 **614.3 ms**，P50 579.0 ms，首次 649.8 ms（20 次，0 失败） | **不通过**（缓存条件见 §7） |
| 无索引首次导入 | 单独记录首批与全量完成 | 首批卡片 **1.57 s**；全量索引完成 **36.77 s** | 已记录 |
| 打开正确会话并验证详情 | 点对会话、详情可读 | 所有 182 次索引场景启动点击校验均通过；无索引 1 次通过 | **通过** |

> 说明：失败均为性能目标未达成；外部可见时间明显晚于内部 `first_conversation_card_built`（约 200 ms），不能把内部渲染回调当作首屏完成时间。

## 5. 分来源暖索引结果（每来源 20 次）

| 来源 | 首屏 P50 | 首屏 P95 | 最大 | 首次样本 | 失败 | 点击→详情可见 P50/P95 | 点击→详情内部就绪 P50/P95 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| claude | 522.6 ms | 559.5 ms | 620.5 ms | 620.5 ms | 0/20 | 451.3 / 467.5 ms | 486.9 / 504.6 ms |
| codex | 546.4 ms | 612.6 ms | 617.0 ms | 551.0 ms | 0/20 | 203.0 / 266.7 ms | 176.0 / 197.6 ms |
| omp | 577.4 ms | 612.0 ms | 614.4 ms | 558.9 ms | 0/20 | 116.8 / 148.5 ms | 43.7 / 52.9 ms |
| pi | 546.5 ms | 614.2 ms | 676.5 ms | 564.8 ms | 0/20 | 92.2 / 116.6 ms | 11.9 / 31.5 ms |
| dsh | 531.1 ms | 593.8 ms | 599.3 ms | 531.1 ms | 0/20 | 102.1 / 119.0 ms | 25.6 / 34.2 ms |
| zcode | 541.4 ms | 625.6 ms | 645.8 ms | 524.4 ms | 0/20 | 94.0 / 128.5 ms | 23.2 / 37.1 ms |
| **合计** | **546.3 ms** | **614.2 ms** | **676.5 ms** | 620.5 ms | **0/120** | **116.8 / 453.3 ms** | **37.9 / 491.9 ms** |

各来源目标项目点击校验的会话消息数分别约：claude 4,419、codex 3,908、omp 360、pi 89、dsh 243、zcode 191；claude/codex 详情耗时显著较高与消息体量一致。

### 5.1 首屏阶段分解（120 次暖启动内部日志）

| 阶段标记 | P50 | P95 | 说明 |
| --- | ---: | ---: | --- |
| `snapshot_query_started → done` | 3.4 ms | 4.6 ms | 只读索引快照总耗时（最大 29.0 ms 出现在首次样本） |
| `run_callback_start` | 169.3 ms | 191.5 ms | 进程启动到 GPUI `run` 回调 |
| `window_open_requested` | 204.2 ms | 227.9 ms | 菜单/键绑定完成、开始创建窗口 |
| `app_new_start` | 293.2 ms | 327.0 ms | 窗口创建完成进入 `PrototypeApp::new` |
| `list_committed` | 294.0 ms | 328.1 ms | 首屏数据提交（仅比 `app_new_start` 多约 1 ms） |
| `first_conversation_card_built` | 321.1 ms | 357.5 ms | 首帧元素构建完成 |
| `next_frame_ready` | 467.0 ms | 535.2 ms | 下一帧回调（首帧布局/绘制/呈现） |
| `index_ready` | 628.6 ms | 697.2 ms | 后台完整统计（n=119，已在首屏之后） |
| 外部 `card_visible_ms` | **546.3 ms** | **614.2 ms** | 用户可见卡片时刻 |
| `sync_started` | — | — | **0/120 次**（暖索引无变化，不触发扫描） |

结论：首屏数据读取已不是瓶颈（3.4 ms）；主要剩余耗时分布在前置进程/GPUI 初始化和首帧呈现（`first_conversation_card_built` 321 ms → `next_frame_ready` 467 ms → 外部可见 546 ms）。本轮把首批可见卡片从 50 降至 12 仅减少约 13–35 ms（已恢复为 50），说明成本主要是 GPUI 首次字体/文本布局与窗口呈现的固定开销，不是卡片数量。

## 6. 写入、冷副本与无索引场景

| 场景 | 样本 | 首屏 P50 | 首屏 P95 | 最大 | 首次样本 | 功能失败 | 说明 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| 其他来源（pi）持续写入，选中 omp | 20 | 581.6 ms | 616.4 ms | 625.9 ms | 520.8 ms | 0 | 运行期间写入器追加 121 行；20/20 次启动日志出现 `sync_started`，列表选择与哈希全部正确 |
| 当前来源（omp）持续写入（其他项目），选中 omp/Periodic | 20 | 592.0 ms | 707.5 ms | 772.3 ms | 540.8 ms | 0 | 写入器追加 125 行；20/20 次启动出现 `sync_started`；首屏仍来自已提交快照，点击哈希全部正确 |
| 新复制索引首次打开（omp） | 20 | 579.0 ms | 614.3 ms | 649.8 ms | 649.8 ms | 0 | 每次用 `cp -c` 新建 665 MB 索引副本；20/20 次 `sync_started` 为 0 |
| 其他来源（pi）目录不可读，选中 omp | 1 | 539.0 ms | — | — | 539.0 ms | 0 | 启动未被不可读来源阻塞，会话哈希正确 |

无索引首次导入（OMP / Periodic，空索引目录，等待后台全量同步）：

| 事件 | 时间（外部） |
| --- | ---: |
| 内部 `snapshot_query_done` | 4.6 ms |
| 内部 `list_committed`（227 条元数据会话） | 1441.7 ms |
| 外部首屏卡片可见 | **1567.7 ms** |
| 外部点击后详情可见 | 1901.1 ms |
| 后台 `sync_completed`（789 会话 / 313,096 消息全量建立） | **36,773.0 ms** |

无索引回退改为元数据优先后，首批从旧实现的 13.96 s 降至 1.57 s；全量建索引仍在后台完成，不阻塞首批点击。

## 7. 缓存条件与限制

- 暖索引场景共享同一份 665 MB 索引副本；首样保留并单独列在表中。运行前 OS 文件系统页缓存已因 fixture 构建和验证预热，因此结果代表**暖索引/暖缓存**条件。
- “新复制的同版本索引”每次通过 APFS clone (`cp -c`) 创建新文件，数据块与源文件共享；测试前未执行管理员 `purge` 清空系统缓存。因此该场景不是严格冷缓存；需要 root `purge` 或物理拷贝到新磁盘后复测才能代表完全冷缓存。
- 来源副本为冻结副本，`ACLIV_PERF_SKIP_WATCHER` 未设置，全部索引场景均开启 watcher；写入场景使用独立副本上的追加写入器（每 250 ms 追加一行合法 JSONL），避免影响用户真实数据。
- ScreenCaptureKit 以约 60 Hz 取帧，外部可见时间误差上限约一帧（~16.7 ms）加回调调度；所有外部时间使用帧 presentation timestamp（PTS）而非内部 `render()` 回调。
- 本轮 fixture 只包含 6 个有数据的来源；Gemini CLI、OpenClaw、OpenCode、Hermes 的空数据/首次导入路径未进行真实大数据测量。旧 schema、数据库 busy/损坏、UI 重试入口、超过 50 条的滚动补页与搜索/索引库页外导航未做端到端 GUI 自动化，仅由单元测试和代码路径检查覆盖。
- 主矩阵（暖/冷/写入）在构建 `486f96bf…` 上完成；之后仅修改无索引回退为先元数据扫描（`db129e66…`），并重新完成无索引场景测量及六来源各一次暖启动抽测（均通过）；其余路径代码未改变。

## 8. 正确性验证汇总

已自动化执行：

| 检查 | 结果 |
| --- | --- |
| 六来源恢复上次来源/项目并点击预期会话（暖索引 6 × 20） | 120/120 通过，匿名会话哈希一致 |
| 新复制索引首次打开并点击预期会话 | 20/20 通过 |
| 其他来源/当前来源持续写入期间启动并点击 | 40/40 通过 |
| 其他来源目录不可读时当前来源启动 | 1/1 通过 |
| 无索引首次导入后首批与详情 | 1/1 通过 |
| 同项目路径跨来源（codex/pi 的 `hz-mcp-chat`，claude/zcode 的 `mcp-chat-hfform`） | 各来源首卡片会话 ID/哈希互不串用；通过 |
| 暖索引无变化时后台不重扫 | 120/120 `sync_started` 为 0 |
| `cargo test --locked -p acliv-core --features desktop --lib -- --test-threads=1` | 114 passed，2 ignored |
| `cargo test --locked -p acliv-desktop` | 12 passed |
| `cargo test --locked -p acliv-web` | 3 passed |

单元测试覆盖但不等于本轮 GUI 实跑的部分：清理排除/子代理边界（`history_cleanup_*`、`omp_subagents_*`）、等时间戳分页稳定排序（`paged_sessions_use_stable_unique_tie_breaker`）、SQLite `-shm` 指纹、watcher 稳定化（4 个 watcher 测试）、迁移和 provider 回归。未完成端到端 GUI 自动化的项目：超过 50 条会话的滚动/搜索/索引库打开、启动中切换来源/项目的竞态、损坏/繁忙数据库上的重试按钮、旧 schema 迁移后的首屏、空会话与分支关系、附件/子代理不出现在主列表。建议按方案逐项补做 UI 自动化或其他人工检查。

## 9. 未达标原因与后续建议

1. **首屏 300/400 ms 目标未达成**：索引快照已压缩到约 3.4 ms，内部 `list_committed` 为 294 ms，但真正可见在 546 ms；额外约 250 ms 来自进程/GPUI 初始化后的首帧布局绘制与窗口呈现（`first_card_built` 321 ms → `next_frame_ready` 467 ms → 外部画面 546 ms）。下一步应优先分解 GPUI 首帧文本/字体初始化、Metal 首帧提交和窗口显示时序，而不是继续在索引读取上优化。
2. **写入场景 P95 707.5 ms**：连续写入使后台 watcher 刷新与启动重叠，当前仍能保证快照优先且不刷空列表；若需达到 500 ms，应进一步减少进程启动首帧呈现时间，并在后台刷新与首帧绘制之间做 CPU/IO 资源隔离或合并启动/ watcher 刷新。
3. **冷缓存未实测**：需要以管理员权限 `purge` 系统缓存，或使用独立磁盘副本重跑“新复制索引首次打开”20 次；届时结果可能高于本报告的 614 ms。
4. **正确性剩余项**：按 §8 未自动化列表补齐 GUI 场景，尤其是迁移/损坏数据库错误恢复、>50 条分页与搜索跨来源、启动中切换来源/项目。

## 10. 复现资料

- 原始逐次结果：`/tmp/acliv-formal/results/runs.jsonl`（每行含配置、外部计时、内部 perf 标记、退出原因；旧的无索引样本标记 `superseded`）
- 首样本列表/卡片/详情截图：`/tmp/acliv-formal/shots/`
- 测量工具源码：`/tmp/acliv-formal/harness2.swift`（ScreenCaptureKit + CGEvent）
- 测试编排脚本：`/tmp/acliv-formal/formal.py`
- fixture provider 副本与对齐索引：`/tmp/acliv-formal/providers/`、`/tmp/acliv-formal/pristine2/search.db`

以上均为本轮临时验证产物，位于 `/tmp`，未纳入仓库。
