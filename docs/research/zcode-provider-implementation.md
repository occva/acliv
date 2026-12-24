# ZCode Provider 调研与实现说明

调研日期：2026-12-24

调研范围：

- 本机 ZCode 数据：`~/.zcode/cli/db/db.sqlite`、`~/.zcode/v2/tasks-index.sqlite`
- acliv 现有 Provider、搜索索引、清理和监听链路

本文记录 ZCode 的存储结构、解析规则、acliv 落地映射和验证结果，供后续维护和扩展参考。

## 1. 结论摘要

- ZCode 把会话正文放在 `~/.zcode/cli/db/db.sqlite`，使用 `session` / `message` / `part` 三张表。
- `part.data` 提供 `text`、`reasoning`、`tool`、`step-start`、`step-finish`、`timeline` 等内容块。
- `session` 表带 `task_type`、`title_source`、`parent_id` 等任务语义；旧版数据库可能缺少后来追加的列。
- 模型和 token 记在 assistant 的 `message.data` 中（`modelId`、`tokens.total`），`session` 表本身没有这些列。
- `message.data.semantics` 决定消息是否属于可见对话、系统注入、压缩摘要或分叉边界。
- 桌面端在 `~/.zcode/v2/tasks-index.sqlite` 的 `tasks` 表维护任务级软删除和导入标记。
- ZCode 没有可按会话恢复的 CLI 或深链，且运行时持有数据库写锁，因此 acliv 仅只读浏览，不提供恢复命令，也不允许删除源会话。
- acliv 通过虚拟 source path `<db.sqlite>#<session_id>` 把每个数据库会话映射成一条独立索引记录；数据库或任务索引变化会触发该来源刷新。

## 2. 本地数据形态

调研时本机 `~/.zcode`：

```text
~/.zcode/
├── cli/
│   └── db/
│       ├── db.sqlite       # 会话正文（约 12 MB）
│       ├── db.sqlite-wal   # 活跃 WAL（约 4 MB）
│       └── db.sqlite-shm
└── v2/
    ├── tasks-index.sqlite  # 桌面端任务索引（软删 / 导入标记）
    ├── tasks-index.sqlite-wal
    └── tasks-index.sqlite-shm
```

调研时统计：

| 表 / 字段 | 数量 |
| --- | --- |
| `session` | 18 |
| `message` | 905 |
| `part` | 3129 |
| `part.type = tool` | 814 |
| `part.type = reasoning` | 521 |
| `part.type = text` | 487 |
| `part.type = step-start / step-finish` | 654 / 642 |
| `part.type = timeline` | 11 |
| `session.task_type = interactive` | 7 |
| `session.task_type = subagent_child` | 11 |

消息语义分布（`message.data.semantics`）：

| `kind` | `transcriptVisibility` | 数量 | 说明 |
| --- | --- | --- | --- |
| `assistant_response` | `visible` | 654 | 助手回答 |
| `system_reminder` | `hidden` | 108 | 环境、模型、技能、日期等注入提醒 |
| `todo_reminder` | `hidden` | 55 | 待办提醒 |
| `user_prompt` | `visible` | 48 | 真人输入（`origin = real_user`） |
| `background_notification` | `hidden` | 29 | 后台任务通知 |
| `timeline_event` | `visible` | 11 | 时间线条目 |

## 3. 数据库结构

### 3.1 `session`

初始 schema 中就有：

- `id`：会话 ID，形态如 `sess_<uuid>` 或 `sess_subagent_agent_<uuid>`；
- `project_id`、`parent_id`、`directory`、`title`；
- `time_created`、`time_updated`、`time_archived`。

后续 migration 追加（旧库可能缺失）：

- `task_type TEXT NOT NULL DEFAULT 'interactive'`；
- `title_source TEXT NOT NULL DEFAULT 'first_input'`（`default` / `first_input` / `generated` / `custom`）。

acliv 的列探测策略：缺 `task_type` 时按“全部列出、`parent_id` 非空即子会话”降级；缺 `title_source` 时按 `first_input` 处理，避免旧库整体消失。

### 3.2 `message` / `part`

- `message(id, session_id, time_created, time_updated, data, sequence)`；
- `part(id, message_id, session_id, time_created, time_updated, data, sequence)`；
- `sequence` 也是后续 migration 追加；缺失时回退到 `time_created, id` / `id` 排序。
- `message.data` 主要字段：
  - `role`：`user` / `assistant`；
  - `time.created`；
  - assistant 顶层 `modelId`；
  - assistant `tokens.total`；
  - `semantics`：`kind`、`source`、`transcriptVisibility`、`origin` 等；
  - `source` 等其余辅助信息。

## 4. 会话筛选与层级

### 4.1 任务类型

桌面端任务列表语义：

- 顶层列出：`interactive`、`fork`、`workflow_parent`；
- 归到父会话下展示：`selection_side_chat`、`subagent_child`、`workflow_child`、`nested_workflow_child`；
- 未知 `task_type` 不列出，避免把状态会话当普通会话暴露出来；
- `fork` 虽然也带 `parent_id`，但在任务列表里是顶层任务，acliv 不把它挂到父会话上。

### 4.2 隐藏条件

从 `~/.zcode/v2/tasks-index.sqlite` 的 `tasks` 表读取：

- `deleted = 1`；
- `migration_source` 非空（通常是桌面端首启导入的会话，避免与原始来源重复）。

被隐藏的父会话，其子会话（按 `parent_id` 关系）一并隐藏，避免顶层出现孤儿。任务索引缺失、无 `tasks` 表或缺少过滤列时视为“没有额外隐藏项”。

### 4.3 空会话与标题

- 没有任何 part 数据的会话不列出（通过 `SUM(LENGTH(part.data))` 判断）。
- 标题规则：
  - 普通会话优先使用库内 `title`；
  - `title_source = default` 或辅助对话的 `generated` 视为占位标题，优先取首条可见真人消息作为标题，再退回库内标题和目录名；
  - 时间字段缺失时回退到数据库 mtime。

## 5. 消息解析规则

### 5.1 可见性

acliv 在每条消息解析后按 `semantics` 覆盖 `kind`：

- `transcriptVisibility == "hidden"` → `kind = "meta"`；
- `role = user` 且 `origin` 存在且不是 `real_user` → `kind = "meta"`；
- `semantics.kind == "compact_summary"` → `kind = "compact_summary"`；
- 字段缺席按真人/可见消息处理，避免旧版数据把整段用户消息误判成 meta。

前端把 `kind != message` 的消息作为过程块折叠展示，因此这些隐藏/注入消息不会进入最终回答流，也不会参与全文搜索（搜索索引只索引 `kind = message`），但仍保留在会话详情的过程详情里可展开查看。

### 5.2 继承历史折叠

ZCode 的分叉/辅助对话会在开头复制父会话历史，末尾放置边界消息：

- `semantics.kind == "fork_notice"`；
- 或 `semantics.kind == "system_reminder"` 且 `semantics.source == "selection_side_chat"`。

解析时记录最后一次边界之前的消息数，完成后把继承段折叠为一条 `system / meta`：

```text
Inherited conversation history omitted
```

同时把 token 累计和模型重置到边界之后。这样分叉会话不会把父会话文本重复带入索引和搜索。

### 5.3 模型与 token

- 模型：assistant 消息的 `data.modelId`，取边界之后最后一条 assistant 的值；
- token：累加 assistant 的 `tokens.total`，边界处重置；
- 对话读接口通过 `SessionContent.stats` 返回 `model`、`tokens_used` 和 `unknown_records`，索引器写入会话元数据。

### 5.4 工具调用

`part.type = "tool"` 的结构：

```json
{
  "type": "tool",
  "callID": "call_...",
  "tool": "Bash",
  "state": {
    "status": "completed",
    "input": { "command": "..." },
    "output": "..."
  }
}
```

映射规则：

- 生成 `tool_use` 消息，记录工具名、`callId` 和格式化后的入参；
- `state.output` / `result` / `error` 生成 `tool_result`；
- `status = error` 或存在 `error` 字段时标记 `is_error`；
- `reasoning` 生成 `thinking`；`text` 在 `synthetic = true` 时生成 `meta`，否则生成普通消息；
- 其余 `step-start`、`step-finish`、`timeline` 等状态块不生成对话消息。

## 6. 关键实现取舍

- **会话级过滤放在扫描阶段**：任务索引隐藏、空会话、未知 `task_type` 在扫描时直接剔除，不进入索引。
- **语义折叠放在消息解析阶段**：隐藏提醒和注入消息统一标记 `meta`，避免前端和搜索各自重复判断。
- **模型与 token 扫描阶段聚合**：扫描时用一次 `message` 表遍历计算每个会话的模型和 token（含边界重置），单会话读取时返回同等统计，保证扫描元数据和索引内容一致。
- **版本号由内容哈希组成**：`session.time_updated` 加 `message` / `part` 表的行数与内容哈希；WAL 变化同时计入来源状态。
- **共享数据库只读**：不提供恢复命令，不提供源会话删除；历史清理只允许删除 acliv 索引副本。
- **隐藏会话直接移除索引**：数据库文件仍存在时，刷新扫描成功但会话不再出现在列表（隐藏、软删或从库中移除）即删除索引行；数据库文件整体缺失或不可读时保留 `source_missing` 副本，避免临时路径不可用导致索引丢失。

## 7. acliv 落地实现

### 7.1 Provider 接入

- `src-tauri/src/session_manager/providers/zcode.rs`：扫描、会话读取、语义处理、统计与测试。
- `src-tauri/src/session_manager/providers/mod.rs`：导出 ZCode 模块。
- `src-tauri/src/session_manager/mod.rs`：
  - 注册 `zcode` 扫描与消息加载；
  - `load_session_content` 对 `zcode` 走带统计的加载路径；
  - 删除会话时拒绝 ZCode（只读来源）。
- `src-tauri/src/paths.rs`：
  - 注册 Provider：`id = zcode`、`name = ZCode`、`env = ACLIV_ZCODE_DIR`、默认 `~/.zcode`；
  - 支持 `ZCODE_STORAGE_DIR`；
  - 归一化 `cli`、`cli/db`、`cli/db/db.sqlite` 到 ZCode home，避免用户选错层级。

### 7.2 虚拟来源与索引

- `source_path = <db.sqlite 绝对路径>#<session_id>`，与仓库内其他共享数据库来源采用同一套虚拟路径模式。
- 会话 revision 由 `session.time_updated` + `message`/`part` 两表的 `COUNT(*)` 与内容哈希组成；数据库 WAL 变化通过 `sqlite_source_state` 同时计入 `db.sqlite` 与 `-wal`。
- 索引器在 `refresh_index` 收尾阶段对 ZCode 做特殊处理：数据库文件仍存在但会话已不在结果中时直接删除索引行；数据库文件缺失、扫描失败或会话已不在结果但仍需保留索引副本时，按既有失败/缺失策略保留旧行并标记 `source_missing`。
- `search_index/manifest.rs` 与 `watcher.rs`：
  - manifest 收集 `cli/db/db.sqlite`、`v2/tasks-index.sqlite` 及 `-wal/-shm/-journal` 边车；
  - 监听更新时观察 `cli/db` 目录、`v2` 目录及任务索引文件；
  - 事件路径仅 `db.sqlite*` 和 `tasks-index.sqlite*` 归属 ZCode；共享数据库变更会触发整来源刷新，不做单会话延迟。
- `search_index/cleanup.rs`：共享虚拟路径天然只允许清理 acliv 索引副本，不会触碰 ZCode 源库；来源可读性检查只打开上述数据库与边车，不递归扫描整个 `~/.zcode`。
- `provider_bucket` / 前端 `PROVIDER_GROUPS` 增加 `ZCode Sessions`，索引分组保持一致。

### 7.3 前端

- `src/App.svelte`：
  - `sources`、`PROVIDER_GROUPS`、`providerDisplayName`、`providerIconSrc` 增加 `zcode`；
  - ZCode 会话禁用删除按钮；
  - 可折叠过程消息的 `kind = meta` 走“系统备注 / Session note”标签，避免隐藏提醒出现空白折叠块。
- 品牌图标位于 `public/brands/zcode.png`，来源署名见 README License。
- README 增加 ZCode 默认路径、任务索引过滤、环境变量和只读说明。

## 8. 验证

### 8.1 自动化测试

新增测试：

- `session_manager::providers::zcode::tests::scans_and_parses_sessions_with_hidden_children_and_semantics`
  - 覆盖任务类型过滤、子会话父链接、`deleted`/`migration_source` 隐藏及父隐藏向子传播、占位标题回落、可见性 meta、工具/思考解析、模型和 token 统计。
- `session_manager::providers::zcode::tests::collapses_fork_inherited_history_and_tokens`
  - 覆盖 fork 边界折叠和边界后 token/模型重置。
- `search_index::tests::zcode_sessions_index_and_removed_tasks_are_pruned`
  - 覆盖索引读写、全文搜索命中、任务索引删除后的索引清理，以及数据库文件缺失时保留 `source_missing` 索引副本。
- `search_index::tests::zcode_history_cleanup_only_removes_index_copy`
  - 覆盖历史清理扫描分类、共享数据库禁止删除源文件、仅清理 acliv 索引副本、清理后刷新不重新导入。
- `search_index::tests::zcode_manifest_and_watch_events_cover_database_and_tasks`
  - 覆盖数据库与任务索引的 manifest 变化检测、监听事件归属和监听目标收集。
- `paths::tests::normalizes_zcode_nested_data_paths_to_home`
  - 覆盖 `cli` / `cli/db` / `db.sqlite` 路径归一化。

执行结果：

```text
cargo test --locked --manifest-path src-tauri/Cargo.toml --lib -- --test-threads=1
111 passed; 0 failed; 2 ignored
cargo test --locked --manifest-path src-tauri/web/Cargo.toml
105 passed; 0 failed

npx svelte-check
0 errors, 0 warnings

cargo check --locked --manifest-path src-tauri/web/Cargo.toml
通过
```

### 8.2 本机真实数据验证

用临时 `ACLIV_HOME`（避免污染现有索引）和真实 `ACLIV_ZCODE_DIR=/Users/lhg/.zcode` 启动 Web 模式，在浏览器中验证：

- 来源列表显示 `ZCode 18 sessions · 2601 messages`（索引消息按 part 展开，多于库内 message 行数）；
- 项目分组为 `mcp-chat-hfform`、`xz-agent`、`qianlu-platform`；
- 子代理会话保留 `parentSessionId`，会话详情可正常读取出项目目录；
- 会话详情中用户消息、助手回复、thinking、tool_use/tool_result 和“Session note / 系统备注”均正常渲染；
- 实时数据库包含 WAL 时只读打开成功，无需写入源库。

## 9. 已知边界与后续可选事项

1. **恢复会话不可用**：ZCode 没有按会话 resume 的 CLI，且运行时持有写锁；当前 `resumeCommand = None`，前端不显示继续入口。
2. **记忆目录未接入**：ZCode 还维护 `cli/memories/projects/<slug>-<hash>/memory/*.md`；acliv 当前不展示记忆，后续若要展示可复用 `sha256(工作区路径)` 前 16 位对应目录的规则。
3. **子会话展示**：当前只保留 `parent_session_id` 关联，不改变前端列表层级；如需在父会话内嵌套展示子代理会话，可在前端基于 `parentSessionId` 做分组。
4. **任务归档**：当前 `archived` 取 `session.time_archived`，未合并 `tasks-index.tasks.archived`；若桌面端归档状态只写任务索引，可按需补充。
5. **旧 schema 兼容**：已按缺列降级处理，但本地样本是较新 schema；后续如果 ZCode migration 拆分或重命名表，需要同步更新 `ZcSchema` 探测与 SQL。
6. **fork / selection side chat 样本**：本机真实数据没有这两类会话，相关行为目前由合成 fixture 覆盖；遇到真实样本后建议再补一次对照验证。
