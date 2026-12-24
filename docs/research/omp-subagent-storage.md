# OMP 子代理会话存储与清理边界调研

调研日期：2026-12-23

本机 OMP 版本：`19.8.11`

上游仓库：

- <https://github.com/can1357/oh-my-pi>
- 会话格式：<https://github.com/can1357/oh-my-pi/blob/main/docs/session.md>
- 子代理说明：<https://omp.sh/docs/subagents>

## 结论

OMP 的 task 子代理不是顶层会话。它是父会话边车目录里的 `.jsonl` transcript：

```text
~/.omp/agent/sessions/<encoded-cwd>/<timestamp>_<sessionId>.jsonl
~/.omp/agent/sessions/<encoded-cwd>/<timestamp>_<sessionId>/
├── <agent>.jsonl          # 子代理 transcript
├── blobs/                 # 图片/工具产物
├── changes.jsonl          # trace
└── ...
```

子代理 transcript 的文件头有：

```json
{
  "type": "session",
  "version": 3,
  "id": "<subagent-session-id>",
  "timestamp": "<subagent-start-time>",
  "cwd": "<project-dir>",
  "parentSession": "/Users/<user>/.omp/agent/sessions/<encoded-cwd>/<timestamp>_<parent-id>.jsonl",
  "forkTrigger": "task"
}
```

因此：

- `parentSession` 是关联父会话的权威字段；
- `forkTrigger: "task"` 表示这是 task 子代理；
- 子代理 transcript 位于父会话同名边车目录内，不是 `sessions/<encoded-cwd>/` 下的一级 `.jsonl`；
- OMP 自己的会话列表只扫描顶层会话文件，嵌套的子代理 transcript 不会作为独立会话出现；
- 目录文件名中的时间戳是会话创建时间，不是最后活动时间；子代理时间应由 transcript 中的事件/消息时间计算。

## 上游源码位置

### 1. 会话目录与边车目录

`packages/coding-agent/src/session/session-manager.ts`：

```ts
function artifactsDirectoryFor(sessionFile: string | undefined): string | null {
	if (!sessionFile?.endsWith(".jsonl")) return null;
	return sessionFile.slice(0, -JSONL_SUFFIX_LENGTH);
}
```

也就是说，主会话文件：

```text
<sessions>/<bucket>/<timestamp>_<sessionId>.jsonl
```

对应的 artifacts 目录是：

```text
<sessions>/<bucket>/<timestamp>_<sessionId>/
```

`docs/session.md` 也说明这是会话产物目录，而不是另一批顶层会话。

### 2. 子代理 transcript 的创建

`packages/coding-agent/src/task/executor.ts`：

```ts
if (options.artifactsDir) {
	subtaskSessionFile = path.join(options.artifactsDir, `${id}.jsonl`);
}
```

子代理会话通过 `SessionManager.open` 打开该文件，并带上：

```ts
{
	parentSession: options.sessionFile ?? undefined,
	forkTrigger: "task",
	suppressBreadcrumb: true,
}
```

因此子代理文件头会同时记录 `parentSession` 和 `forkTrigger: "task"`。

### 3. OMP 自身如何列出会话

`packages/coding-agent/src/session/session-listing.ts`：

```ts
/**
 * Every top-level session file under `sessionsRoot` (subagent transcripts
 * nested below a session are not), newest mtime first.
 */
export async function listSessionFiles(sessionsRoot = getSessionsDir()) {
	return await statNewestFirst(await scanBucketFiles(sessionsRoot, "*.jsonl"));
}
```

`docs/session.md` 的存储布局也把子代理 transcript 归入边车产物，而非独立会话；`omp.sh/docs/subagents` 说明子代理是“separate omp session”，但在父会话的 Agent Hub 中管理，而不是作为普通顶层会话出现在恢复选择器中。

## 本地实测快照

本次检查时的本机情况：

- `~/.omp/agent/sessions` 下：
  - 顶层 OMP 会话 `.jsonl`：约 218 个；
  - 嵌套 `task` 子代理 transcript：217 个；
  - 其中 217 个有 `parentSession`；
  - 213 个 `parentSession` 指向仍存在的父会话文件；
  - 4 个是父会话已不存在的孤儿 transcript。
- 已有搜索索引中曾同时存在：
  - 171 条嵌套子代理记录（全部 `last_active_verified = 0`）；
  - 218 条正常顶层 OMP 会话（`last_active_verified = 1`）。

这 171 条是旧版索引把边车内的子代理 `.jsonl` 误当成顶层会话后留下的记录。它们在磁盘上仍属于父会话的边车文件，并不是“本地目录已经删除，只有数据库还有”的会话；它们后来已通过索引刷新逻辑从 `sessions` 表中移除。

## ACLIV 当前处理

### 会话发现

- OMP 只接受 `sessions/<encoded-cwd>/<timestamp>_<sessionId>.jsonl` 这种一级会话文件；
- 边车目录内的 trace、blob 元数据、子代理 transcript 一律不作为独立会话；
- `is_omp_session_candidate` 只接受相对 `ACLIV_OMP_DIR` 恰好两级的 `.jsonl` 文件。

### 索引清理

- 成功扫描 OMP 后，旧版误收录的嵌套 OMP 子代理/trace 索引记录会被删除；
- 这不是“上游删除文件后保留的 ACLIV 副本”，因此不会保留为 `source_missing`；
- 清理扫描本身也会过滤掉这类索引路径。

### 历史清理

父会话候选会：

- 读取父会话自己的已验证最后活动时间；
- 扫描同名边车目录内带 `parentSession`、`forkTrigger: "task"` 的子代理 transcript；
- 读取子代理 transcript 尾部的事件/消息时间；
- 取父会话与已关联子代理中最晚的已验证活动时间，作为整组的最后活动时间。

这样：

- 父会话旧、但子代理昨天仍在活动时，整组不会被判为过期；
- 子代理不会被单独列为「无法确认」候选；
- 删除父会话本地文件时，整个同名边车目录（包括子代理 transcript、trace、blob 附件）按父会话归属一起删除；
- 只清理 ACLIV 时，保留整个边车目录。

### 父会话判定缺失或不可读时

- `parentSession` 缺失、无法解析、或边车目录无法读取时，不把子代理单独视为可信会话；
- 若父会话文件存在但子代理 transcript 无法确认最后活动时间，父会话组按保守方式变为「无法确认」，不执行本地文件删除；
- 不使用目录名时间、创建时间或文件修改时间冒充最后活动时间。

## 目前 UI 可见性

当前 OMP 子代理没有独立会话展示入口：

- 会话列表、搜索、历史清理候选列表都不显示 OMP 子代理为独立会话；
- 在父会话聊天记录中只能看到 `task` 工具调用及其返回结果；
- 在历史清理预览展开父会话的「本地文件」时，可看到边车中的子代理 `.jsonl` 文件路径；
- 父会话的清理时间会反映关联子代理的活动。

如果后续需要在界面中浏览子代理内容，建议在父会话详情内做可折叠的「子代理会话」区域，按 `parentSession` 关联展示，仍不作为独立历史清理候选。这样既保留子代理内容，也不会重复产生顶层会话噪声。

## 相关测试

- `session_manager::providers::utils::tests::omp_only_top_level_session_files_are_candidates`
  - 顶层会话才可作为 OMP 会话；
  - 边车 trace、嵌套子代理、孤儿边车文件均排除。
- `session_manager::providers::pi::tests::omp_sidecar_trace_files_are_not_scanned_as_sessions`
  - 扫描只返回父会话；
  - `omp_subagent_activity` 只聚合 `parentSession` + `forkTrigger: "task"` 的子代理，忽略 trace 和其他父会话的子代理。
- `search_index::tests::omp_subagents_fold_into_parent_cleanup_and_legacy_rows_are_pruned`
  - 旧嵌套子代理索引记录在刷新时被清理；
  - 活跃子代理保护父会话组；
  - 子代理也过期后父会话候选继承组内最新活动时间；
  - 删除父会话时一并删除边车目录。

## OMP 的自动删除与存储清理机制

调研上游仓库后确认：**OMP 没有默认开启的“自动删除顶层会话”功能**。它提供的是手动删除和按需运行的 `omp gc` 存储维护；其中唯一会自动触发的是可选的会话文件压缩，不是删除会话。

### 1. 手动删除

- TUI 的 resume picker 中按 `Delete` / `Backspace`（`app.session.delete`）可删除选中会话；
- `/delete` 删除当前持久化会话并切换到新的空会话（新的空会话延迟创建文件）；
- `SessionManager.dropSession()` 调用 `deleteSessionWithArtifacts()`：
  - 删除顶层 `.jsonl`；
  - 删除同名 artifacts 目录（包括子代理 transcript、blob、trace 等）；
  - 清理 `history.db` / `stats.db` 相关记录及 shell 重写 journal；
- 这是用户主动操作，不是定时自动清理。

### 2. `omp gc` 存储维护

相关文件：

- `packages/coding-agent/src/commands/gc.ts`
- `packages/coding-agent/src/cli/gc-cli.ts`
- `packages/coding-agent/src/cli/gc-settings.ts`
- `docs/session.md` 的 “Manual storage maintenance” 一节

使用方式与默认值：

| 设置 / 参数 | 默认值 | 行为 |
| --- | --- | --- |
| `omp gc` 无 `--apply` | dry-run | 只预览，不改文件 |
| `gc.archive` | `true` | 显式运行 GC 时归档冷会话 |
| `gc.coldArchiveAfterDays` | `30` | 至少闲置 30 天才归档 |
| `gc.retainNewestGlobal` | `20` | 全局保留最新 20 个活跃会话，不归档 |
| `gc.retainNewestPerCwd` | `10` | 每个项目目录保留最新 10 个活跃会话，不归档 |
| `gc.blobs` | `true` | 清理未被引用的 blob |
| `gc.wal` | `true` | checkpoint SQLite WAL |
| `gc.stale` | `false` | 清理失效 session markers、breadcrumbs、旧 debug reports 等 |
| `gc.compress` | `false` | 透明压缩闲置会话文件 |
| `gc.strip` | `false` | 清理闲置 transcript 中可重放的 provider 状态 |
| `gc.autoCompress` | `false` | 唯一自动触发的后台 GC 运行，且只做压缩 |

**归档不等于自动删除：**

- 归档逻辑是 `runArchiveGc()`：
  - 跳过运行中的会话、刚写入的会话，以及仍活跃的嵌套子代理会话；
  - 用会话文件所有权 lease 防止归档时被其他进程写入；
  - 满足天数、保留数量和活跃性条件后，把顶层 `.jsonl` 压缩移动到：
    ```text
    ~/.omp/agent/archive/sessions/<relative-path>.jsonl.gz
    ```
  - 同名 artifacts 目录（含子代理 transcript、blobs、trace）一起移动到归档位置；
  - 从 `history.db` / stats DB 中清理对应索引记录；
  - 这是一个“移动 + gzip 归档”，不是把会话内容直接删除；
- `hasLiveNestedSessions()` 会检查 artifacts 目录里的嵌套子代理；只要仍有活跃嵌套会话，就不归档父会话；
- `moveSessionWithArtifacts()` 负责移动父 transcript 和整个 artifacts 目录，这再次印证 OMP 将子代理 transcript 作为父会话资产，而不是独立会话。

### 3. 自动执行的范围

- 交互式启动时，`main.ts` 只检查 `gc.autoCompress`；
- 开启 `gc.autoCompress` 后，`scheduleGcAutoCompress()` 最多每 24 小时启动一次 detached：
  ```text
  omp gc --compress --apply --agent-dir <agentDir>
  ```
- 该自动任务：
  - 只在 APFS / NTFS 等支持透明压缩的文件系统上执行；
  - 只处理超过 `gc.compressAfterDays`（默认 7 天）的闲置会话文件；
  - 只压缩文件，不归档、不删除会话；
  - 通过 `gc-auto-compress.log` 的 mtime 限制频率，并用 OS lock 防止并发重复运行；
  - 默认关闭。

### 4. 容易混淆的“外部自动删除”

OMP 设置中还有：

```text
providers.antigravity-cli.conversationSweep = true
```

它会在每天清理 **Antigravity CLI（`agy`）** 账户中闲置超过 14 天的对话。这是外部 provider 的会话存储，**不是 OMP 自己的 `~/.omp/agent/sessions` transcript**；OMP 不会因为该设置删除本地 OMP 顶层会话或边车子代理文件。

### 5. 对 ACLIV 清理逻辑的影响

- 不能把“会话文件不在 `~/.omp/agent/sessions` 中”直接等同于“原件已彻底不存在”：
  - 可能是 OMP GC 已归档到 `~/.omp/agent/archive/sessions/`；
  - ACLIV 应将其视为原会话已从活跃目录移走，但仍属于 OMP 归档资产，不主动删除归档；
- OMP 归档时会整组移动父会话 + 子代理 artifacts，和 ACLIV 的“父会话拥有边车子代理、整组删除”模型一致；
- ACLIV 当前“仅 ACLIV”清理只删除自己的 `search.db` 副本，不会触碰 OMP 活跃文件或归档，因此不会破坏 OMP 的归档恢复能力；
- OMP 的归档、compress、strip 不是自动删除；如果用户希望彻底删除本地 OMP 会话，应使用 OMP 自己的 `/delete` / picker 删除，而不是依赖 GC。

## 待决产品问题

当前实现选择“隐藏 OMP 子代理，归属父会话”，符合 OMP 顶层会话语义和清理安全边界。

如果要让用户浏览子代理对话，需要另行确定：

1. 只在父会话详情中折叠展示，还是放进会话列表；
2. 是否支持搜索子代理消息；
3. 子代理是否参与“最近会话”列表；
4. 子代理搜索/删除是否始终跟随父会话组。

建议保持 OMP 子代理不作为独立清理候选，只允许在父会话详情中查看。
