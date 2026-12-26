# 搜索索引精简与仅本程序数据库维护方案

状态：方案已确认，功能待实现。2026-12-26 基于本机索引数据分析。

本文包含两个相互关联的能力：

1. **可选精简索引**：在「设置 → 索引」提供一个显式按钮，把索引中不参与全文检索的工具输出、工具调用与思考过程正文清空，并压缩数据库，把 `search.db` 从约 776 MB 降到约 145 MB。默认仍使用完整索引，用户主动点击后才生效。
2. **历史清理的数据库补充（仅本程序范围）**：历史清理的「仅清理 ACLIV 索引」分支只删除 ACLIV 自己的索引数据，不触碰各 CLI 的原始会话文件。本方案补充该分支在数据库层面的两个缺口：删除行后库文件不会变小，需要一个独立的「压缩数据库（VACUUM）」操作；精简索引会改变清理排除指纹的来源，需要把指纹持久化到库里。不改变「仅清理 ACLIV」的语义与安全边界。

与 [历史对话清理](../core/history-cleanup.md) 相关的内容以该文档为准；本文只描述新增的数据库侧维护能力及精简索引对它的影响。

## 1. 实测数据

本机索引 `~/Library/Application Support/acliv/search-index/search.db`（2026-12-26 实测）：

- 文件大小：776,507,392 字节（约 776 MB）。
- 795 个会话、322,108 条消息。
- 来源分布（正文为 `messages.content_text` 的 UTF-8 字节数）：

| 来源 | 会话 | 消息 | 正文字节 |
|---|---:|---:|---:|
| codex | 443 | 125,391 | 269 MB |
| omp | 233 | 170,919 | 242 MB |
| claude | 44 | 17,454 | 28.5 MB |
| pi | 49 | 4,664 | 8.5 MB |
| zcode | 23 | 3,437 | 6.3 MB |
| dsh | 3 | 243 | 0.5 MB |

- 结构与占用：

| 部分 | 大小 | 说明 |
|---|---:|---|
| `messages` 表页 | 683.6 MB | 其中 `content_text` 约 555 MB、`search_text` 约 23 MB、其他文本/记录开销约 105 MB（含溢出页尾部空洞） |
| `messages_fts*` | 约 65 MB | FTS5 外部内容表，仅索引 `kind='message'` |
| 其他索引与表 | 约 23 MB | sessions/timestamp/sidechain/sync_log 等 |
| 空闲页 | 约 6.8 MB | `freelist_count`，占比很小 |

- 按消息类型拆分（正文约 555 MB）：

| role / kind | 正文字节 | 是否进入 FTS |
|---|---:|---|
| tool / `function_call_output` | 229 MB | 否 |
| tool / `tool_result` | 198 MB | 否 |
| assistant / `tool_use` | 41 MB | 否 |
| assistant / `thinking` | 37 MB | 否 |
| developer / `message` | 19 MB | 是 |
| assistant / `message` | 18 MB | 是 |
| assistant / `function_call` | 8.6 MB | 否 |
| user / `message` | 3.3 MB | 是 |
| 其他（meta/compact_summary/custom 等） | < 2 MB | 仅 `kind='message'` 进入 |

结论：

- 数据库没有明显的重复或垃圾数据。全部 795 个会话都仍能对应来源；没有 `source_missing=1` 的会话；按正文精确去重只能省约 63 MB（约 8%）。
- 数据库大是因为**本地历史消息多，且把所有工具输出、工具调用和思考过程的完整正文都存进了索引**。
- FTS 实际只索引 38,518 条 `kind='message'` 记录（user/assistant/developer/custom）。占正文约 93% 的非 `message` 内容（工具输出、`tool_use`、`thinking`、`function_call` 等）目前只用于：
  1. FTS 无命中时的子串回退搜索（`search_content_substring` 对 `messages.content_text` 做 `instr`）；
  2. 源文件已缺失（`source_missing=1`）会话的详情回退读取（`get_indexed_session_messages`）。
- 在副本上验证过：
  - `VACUUM`：776.5 MB → 777.0 MB，无收益；FTS `optimize` 反而增加约 4.7 MB。
  - 清空 `kind<>'message'` 的 `content_text` 后执行 `VACUUM`：776.5 MB → **144,949,248 字节（约 145 MB）**，缩小约 5.35 倍。

## 2. 目标与非目标

### 目标

- 在「设置 → 索引」提供**可选**索引精简入口；新旧数据库默认均不启用、不自动执行。
- 用户确认后，索引不再保存非 `kind='message'` 的正文，并压缩数据库释放空间；结果展示处理前后大小。
- 支持恢复完整索引（重新扫描来源重建）。
- 历史清理继续只提供「仅清理 ACLIV 索引」这一本程序清理分支时，数据库侧行为完整：
  - 删除会话/消息/FTS/空项目/同步日志，保留本地原文件；
  - 写入最小化排除信息；
  - 可独立「压缩数据库」回收删除产生的空闲页；
  - 精简索引后，清理排除指纹仍然正确，不因正文清空而失效。
- 桌面端（GPUI）与 Web 端同步实现、功能对等（Web 端需要登录鉴权），共享 `acliv-core` 实现与数据库状态。

### 非目标

- 不自动精简、不自动清理历史会话，不触碰各 CLI 的来源文件。
- 不改变 FTS 分词、搜索命中逻辑、消息详情读取原始文件的路径。
- 首期不做正文压缩（zstd）或按条截断；如需保留工具输出的子串搜索，可作为后续独立方案。
- 不改变历史清理的时间筛选、扫描边界、依赖分组、确认流程与安全校验。

## 3. 术语与模式

- **索引内容模式**：数据库级设置，保存在 `index_meta` 表，`content_mode` 取值：
  - `full`（默认）：所有消息保存完整 `content_text`，行为与 1.1.0 一致。
  - `slim`（用户主动开启）：只对 `kind='message'` 保存完整 `content_text`；其他 kind 保存空字符串并标记 `content_omitted=1`。
- 其他列保持原样：`role`、`kind`、`name`、`call_id`、`tool_names`、`ts`、`seq`、`is_sidechain`、`model`、`is_error`、`truncated` 等都不删；各项会话/消息计数仍为原始数量，列表卡片显示不变。
- `messages.search_text` 现状只对 `kind='message'` 生成，精简模式不改这一规则；FTS 触发器和索引结构不变。
- `messages.content_omitted`：新列，0/1，用于区分「索引保存了正文但内容为空」和「精简模式未保存正文」。

### 3.1 已存在与新增能力对照

| 能力 | 现状 | 本文计划 |
|---|---|---|
| 历史清理：仅清理 ACLIV 索引 | 已实现，默认删除位置；保留本地文件；删除库内会话/消息/FTS/空项目/同步日志，写 `cleaned_sessions` 排除 | 保持语义不变，不新增删除逻辑 |
| 删除后回收空间 | 未提供；结果只展示库大小变化，空闲页留给 SQLite 复用 | 新增 `PREPARE`/预检 + 独立「压缩数据库」(`VACUUM`) 操作与可回收空间统计 |
| 清理排除指纹 | 删除库会话时从 `messages` 行现场计算 `fingerprint_db_messages` | 索引时持久化 `sessions.cleanup_fingerprint`；精简模式下删除仍能生成正确指纹 |
| 精简索引（去除非检索正文） | 未实现 | 可选模式 + 设置按钮 + 确认/进度/恢复完整索引 |
| 状态信息 | `SearchIndexStatus` 只有大小/计数等 | 增加 `contentMode`、`reclaimableBytes`、精简后保留正文的说明所需字段 |

## 4. 精简索引的设计

### 4.1 存储规则

- 索引写入统一经过 `indexer`：在 `full` 模式写 `message.content` 原文；在 `slim` 模式，仅当 `message.kind == "message"` 时写原正文，否则写 `""` 并置 `content_omitted = 1`。
- 增量同步、重建索引、启动后的同步都读取同一模式，不能出现「精简后下一次刷新又把工具正文写回来」。
- `sessions.message_count`、`has_tool_use` 等元数据照常写入，列表、统计、分组、搜索命中数量口径不变。
- 历史清理指纹：索引器解析完来源后，在丢弃正文前先计算 `history_content_fingerprint(&content.messages)`，再经 `history_cleanup_fingerprint(provider_id, source_path, ...)`（OMP 还要读边车指纹）写入 `sessions.cleanup_fingerprint`。删除会话时直接读取该列；旧库该列为空时回退到现有 `fingerprint_db_messages` 逻辑（仅完整模式可行）。

### 4.2 源文件已缺失的会话（重要取舍）

`source_missing=1` 的会话是 ACLIV 里唯一的副本：桌面端 `Transcript::load` 和 Web 端都会用 `get_indexed_session_messages` 从索引回填详情。精简模式若清空它们的工具输出/思考正文，会造成不可恢复的详情缺失，因此已确认：

- 切换到 `slim` 时，只清理 `source_missing = 0` 的会话；已标记 `source_missing = 1` 的会话保留现有完整正文（即使模式为 `slim` 也不清）。
- 精简后新产生的 `source_missing` 会话，索引里只会有 `kind='message'` 正文，工具输出/思考不可再查看（列表与详情需用 `content_omitted` 提示「索引已精简，未保存该条内容」）。
- 恢复完整索引时，能从来源重新读到的会话恢复完整内容；来源已缺失且之前被清空的条目无法恢复，界面须明示。

本机当前没有 `source_missing=1` 的会话，因此实测可达到约 145 MB。若未来这类会话很多，精简收益会相应减少，但仍保留「最后一份可读内容」。

### 4.3 搜索与详情行为

| 功能 | `full` | `slim` |
|---|---|---|
| FTS 全文搜索（正常消息） | 不变 | 不变（FTS 只索引 `kind='message'`） |
| FTS 命中 snippet / 高亮 | 不变 | 不变 |
| FTS 无命中时的子串回退 | 搜索所有消息 `content_text` | 只能命中 `kind='message'`；工具输出/思考里才有的文本不再命中 |
| 正常会话详情 | 从来源文件加载 | 从来源文件加载，不受影响（工具输出、思考照常显示） |
| 仅 ACLIV 副本详情 | 从索引读取全部内容 | 普通消息正常；`content_omitted=1` 的条目显示占位提示；切换时保留的 `source_missing` 会话不受影响 |
| 历史清理 | 不变 | 依赖持久化指纹后保持原有语义（仅删库/排除记录） |

界面与确认框必须明确告知「工具输出/思考正文不再进索引，无法搜索或从索引恢复」。暂不把该提示做成可选开关之外的额外模式。

### 4.4 精简与恢复操作

核心函数（`crates/acliv-core/src/search_index/`，名字可调整）：

- `get_index_content_mode() -> Result<SearchIndexContentMode, String>`：读 `index_meta`，缺省为 `full`。
- `set_index_content_mode(mode)` 仅内部使用；对外暴露：
  - `slim_search_index() -> Result<IndexMaintenanceResult, String>`：
    1. 获取现有 `INDEX_WRITE_LOCK`，与同步、重建、监听刷新、历史清理互斥；
    2. 打开可写连接并执行迁移；
    3. 事务内：写 `content_mode='slim'`；为 `source_missing=0` 的会话补齐 `cleanup_fingerprint`；将这些会话中 `kind<>'message' AND content_text<>''` 的行更新为 `content_text=''、content_omitted=1`（FTS 触发器按当前 `search_text` 行为保持不变；注意大批量更新的耗时与 WAL 体积）；
    4. 提交后执行 `PRAGMA wal_checkpoint(TRUNCATE)` 和 `VACUUM`；`VACUUM` 失败不回滚精简状态，单独报告「已精简，压缩失败，可重试压缩」；
    5. 返回 `db_size_before`、`db_size_after`、`slimmed_messages`、`kept_source_missing_sessions`、`reclaimed_bytes`（以及可选的 warning）。
  - `restore_full_search_index() -> Result<RebuildSearchIndexResult, String>`：
    1. 事务内将 `content_mode` 写为 `full`；
    2. 在锁内执行完整重建（现有 `rebuild_index` 逻辑，保留 `cleaned_sessions` 与仅 ACLIV 记录规则）；重建期间继续持有同一把写锁；
    3. 已精简且来源缺失的条目无法恢复，结果中返回不可恢复数量/提示。
  - `compact_search_index() -> Result<IndexMaintenanceResult, String>`：只做 `VACUUM`，不改模式、不删记录；返回前后大小与回收量。
- `search_index::SearchIndexStatus` 增加字段：
  - `content_mode: "full" | "slim"`
  - `reclaimable_bytes: i64`（由 `PRAGMA freelist_count * page_size` 估算，页统计允许略保守）
  - 可选 `omitted_messages: i64`（`content_omitted=1` 的行数，用于设置页说明正在生效的精简范围）
  - 可选 `source_missing_sessions: i64`（保留完整副本的会话数）

### 4.5 并发、磁盘与失败处理

- 所有变更索引的操作（同步、刷新、重建、清理、精简、恢复、压缩、删除会话）都走同一把 `INDEX_WRITE_LOCK`；执行期间监听触发的事件在锁外排队，结束后按正常增量流程处理，不把精简掉的内容写回。
- 精简/压缩前检查磁盘可用空间：`VACUUM` 需要临时空间（通常接近当前库大小）；不足时拒绝并在界面说明。
- 精简与恢复到临时失败时保留原库可用：事务保证 `content_mode` 与行清空一起提交；若 `VACUUM` 中断，下次可继续通过「压缩数据库」完成。可进一步采用「建新库到临时文件 → 校验 → 原子替换」方案，但首期优先沿用现有锁 + 事务 + VACUUM，避免文件替换与并发读连接处理（实现时按测试结果决定）。
- Web 多客户端共享同一数据库：模式与状态来自数据库，不写 localStorage；一个客户端精简后，其他客户端刷新状态即可看到新大小/模式。

## 5. 设置界面与 API

### 5.1 设置 → 索引（桌面端与 Web 端）

在现有索引概览「同步 / 重建 / 历史清理」按钮附近增加：

1. **索引内容状态行**：显示当前为「完整索引」或「精简索引（仅保留可检索正文）」，以及数据库大小与可回收空间（`reclaimable_bytes > 0` 时展示）。
2. **「精简索引…」**（仅 `full` 模式显示）：
   - 点击先弹确认框：展示当前库大小、预计释放空间、受影响的非消息正文说明、源缺失会话处理说明、不可撤销提示（可重新扫描来源恢复完整索引）。
   - 确认后按钮进入「精简中…」禁用态；完成后刷新状态、列表和搜索结果。
3. **「恢复完整索引…」**（仅 `slim` 模式显示）：确认后执行完整重建；提示耗时和「来源已缺失的会话无法恢复」。
4. **「压缩数据库」**（两种模式都存在；`reclaimable_bytes` 为 0 时可禁用或显示无可回收空间）：
   - 说明这是仅针对 ACLIV 自身 `search.db` 的 `VACUUM`，不会修改本地会话文件。
   - 确认后执行，完成后展示大小前后值。
5. 索引操作互斥：任一后台索引任务执行时以上按钮和现有同步/重建一起禁用；错误以现有 `index_action_message` / toast 形式提示。
6. 历史清理结果中补充提示：删除后若 `reclaimable_bytes` 可观，显示「可在 设置 → 索引 压缩数据库回收空间」；不自动执行 `VACUUM`。

文案需同步加入 `src/ui/settings.rs` 的 `SETTINGS_T`、`web/frontend/src/lib/i18n/zh.ts` 与 `en.ts`，示例：

- 中文：
  - 标题/状态：`索引内容`、`完整索引`、`精简索引`、`精简索引（仅保留可检索正文）`
  - 按钮：`精简索引…`、`恢复完整索引…`、`压缩数据库`
  - 精简确认：`将清除索引中工具调用、工具输出和思考过程的正文，仅保留正常消息正文与元数据。原会话文件不会被修改；完成后约可释放 {size}。精简后这些内容无法在 ACLIV 中搜索，源文件已缺失的会话也无法从索引恢复。此操作需要压缩数据库，期间请勿退出。`
  - 恢复确认：`将重新扫描全部来源并重建完整索引，期间搜索与列表会暂时不可用。原文件已缺失的会话无法恢复精简时移除的内容。`
  - 压缩确认：`压缩只针对 ACLIV 自己的搜索数据库，不会修改或删除本地会话文件。需要约 {size} 的临时磁盘空间。`
- English 对应同义翻译（保持键值成对）。

### 5.2 API 与调用入口

Web 端沿用现有鉴权中间件与 `spawn_blocking`，在 `web/backend/src/main.rs` 现有 `/search/index/*` 路由旁新增：

- `GET /api/search/index/status`：返回新增 `contentMode`、`reclaimableBytes`（及可选 `omittedMessages`、`sourceMissingSessions`）。
- `POST /api/search/index/slim`：执行 `slim_search_index()`，返回 `IndexMaintenanceResult`。
- `POST /api/search/index/restore-full`：执行 `restore_full_search_index()`，返回重建结果与不可恢复提示。
- `POST /api/search/index/compact`：执行 `compact_search_index()`。

桌面端在 `src/app.rs` 的索引操作流程增加对应 action（复用 `run_index_action`/模态确认/`index_busy`/`index_action_message` 模式），调用同一组 `acliv-core` 函数；`web/frontend/src/lib/api.ts` 增加对应方法与类型，`App.svelte` 设置页增加按钮和确认框。

## 6. 仅本程序清理（历史清理数据库补充）的边界

用户已确认本轮只需要「仅本程序」的清理，不删除来源工具的会话文件。现有实现与需要补充的部分如下：

- **保留不变**：`cleanup_delete_files=false` 即「仅清理 ACLIV 索引」是默认删除位置。只删除 `search.db` 中的会话/消息（FTS 触发器同步删除）、无会话的项目、对应 `sync_log` 行；写入 `cleaned_sessions` 最小排除信息（来源、会话 ID、源路径、内容指纹），不保存正文；来源文件字节不变。扫描仍需完整检查来源范围（无法确认来源目录时不自动降级删库），见历史清理文档 §4。
- **数据库补充 1：持久化清理指纹**。在 `sessions` 增加 `cleanup_fingerprint TEXT`（schema v4）。索引写入/重建时保存；历史清理删除库会话时直接读取，不再要求 `messages.content_text` 为完整正文。迁移旧库时，在首次精简或首次清理前从现有 `messages` 计算并回填（仅在完整模式可行）。这样精简索引后，既有的「只删库、阻止再次导入」逻辑仍然正确。
- **数据库补充 2：压缩数据库**。`VACUUM` 独立于删除动作，仅在用户点击「压缩数据库」时执行，预检可回收空间、磁盘余量、写锁与 WAL；失败不改变清理结果与模式。删除操作本身不自动 `VACUUM`。
- **数据库补充 3：可观测性**。状态增加 `reclaimableBytes`、`contentMode`、`omittedMessages`，历史清理结果保留 `db_size_before/after` 并提示可回收空间；不承诺删除后文件立即变小。
- 不需要新增「仅本程序」的会话删除接口、不需要改 `cleaned_sessions` 表结构；唯一需要改表的是 `sessions` 指纹列、`messages.content_omitted` 与 `index_meta`。

## 7. 验收场景

| 场景 | 预期 |
|---|---|
| 全新数据库，默认模式 | `content_mode=full`；行为与 1.1.0 一致，设置页显示「完整索引」 |
| full 模式下点击「精简索引…」并确认 | 非 `message` 消息 `content_text` 为空且 `content_omitted=1`；`message` 与所有元数据不变；FTS 搜索与高亮不变；库文件缩小；设置显示精简模式与实际大小 |
| 精简模式增量刷新/监听/重建 | 新导入的非消息正文不会被写回；`message` 内容、计数、列表、详情（来源存在时读文件）不受影响 |
| 精简模式下搜索工具输出独有文本 | FTS 无命中后子串回退不再命中该工具输出；普通消息文本搜索正常；提示文案已说明 |
| 精简模式下的 `source_missing` 会话 | 切换前已标记缺失的会话保留原完整内容，仍可查看/搜索；新变缺失的工具输出显示 `content_omitted` 占位，不假装有内容 |
| 精简后「恢复完整索引」 | 来源可读的会话恢复完整正文与 FTS；不可恢复的缺失副本给出数量/提示；模式变回 `full` |
| 精简后执行历史清理（仅删 ACLIV） | 原会话文件字节不变；删除成功；排除指纹写入 `cleaned_sessions`；刷新/重建/重启后该对话不重新出现；原会话出现新活动后恢复导入 |
| 仅删 ACLIV 清理后压缩数据库 | 空闲页被回收，库文件变小或保持不变但不损伤数据；失败不影响已完成的清理 |
| 精简/压缩进行中触发同步、重建、清理、再次点击 | 请求被互斥拒绝或排队，不并发写索引；完成后列表/搜索状态一致 |
| 磁盘空间不足执行精简/压缩 | 预检拒绝，库保持可用，设置页显示错误原因 |
| Web 未登录调用新增 `/search/index/slim`、`/restore-full`、`/compact` | 返回 401/未授权，同现有保护路由；登录后调用成功并返回与桌面一致的结构 |
| 中英文切换 | 所有新增设置文案在 `zh.ts` 与 `en.ts`、`SETTINGS_T` 成对存在，无缺失键 |

## 8. 实现步骤（后续执行）

1. **数据层**（`crates/acliv-core/src/search_index/`）：
   - `schema.rs`：v4 迁移，新增 `index_meta`、`sessions.cleanup_fingerprint`、`messages.content_omitted`；同步测试夹具迁移断言。
   - `indexer.rs`：按模式写正文；计算并保存清理指纹；精简模式回归测试。
   - `query.rs` / `types.rs` / `status.rs`：状态字段、`IndexedMessage.content_omitted`、子串回退条件、`get_session_messages` 返回字段。
   - `cleanup.rs`：删除时优先使用持久化指纹；补充仅删库测试。
   - `mod.rs`：`slim_search_index`、`restore_full_search_index`、`compact_search_index`、`get_index_content_mode`，全部走 `INDEX_WRITE_LOCK`。
2. **桌面端**：`src/app.rs` 动作/确认/状态刷新；`src/ui/settings.rs` 按钮与状态；`src/ui/detail.rs` / `src/app/conversation.rs` 对 `content_omitted` 的仅索引详情占位。更新 `SETTINGS_T`。
3. **Web 端**：`web/backend/src/main.rs` 路由与鉴权；`web/frontend/src/lib/api.ts` 类型/方法；`App.svelte` 设置页按钮/确认；`zh.ts`/`en.ts`。
4. **测试**：`acliv-core` 搜索索引（精简、FTS 不变、回退、仅 ACLIV 清理排除、恢复、互斥、状态）、Web 路由鉴权、桌面编译与设置页面手动验证。

## 9. 已确认决策

1. **默认值**：新旧数据库均默认 `full`，只有用户显式点击「精简索引…」并确认后才切换为 `slim`；不自动精简。
2. **`source_missing` 会话**：切换到 `slim` 时跳过已缺失来源的会话，保留其最后一份完整内容；精简后新变为缺失的条目标记 `content_omitted` 并使用占位提示；恢复完整索引时对来源仍缺失且无法恢复的条目给出明确提示。
3. **按钮位置与文案**：放在「设置 → 索引」现有「同步 / 重建 / 历史清理」旁，按钮为「精简索引…」「恢复完整索引…」「压缩数据库」。
4. **工具输出的子串搜索**：首期不保留；精简后 FTS 无命中时的子串回退只命中正常消息（`kind='message'`）。若将来必须保留工具输出子串搜索，另行评估正文压缩存储方案。
5. **Web 端范围**：桌面端与 Web 端同步实现，共用数据库中的内容模式与同一套 `acliv-core` 操作；Web 新增路由走现有鉴权。
6. **历史清理范围**：只涉及现有的「仅清理 ACLIV 索引」分支（默认删除位置，保留本地会话文件），数据库补充为持久化清理指纹、独立「压缩数据库」操作与状态/可回收空间展示；不新增或改变来源文件删除逻辑。
