# ACLIV AI 接入方案

建议将这个功能正式定义为 **ACLIV 的 AI 集成能力（AI Integration）**，作为产品的一项独立功能进行维护。

根据两端现有的技术架构，分别采用最适合自己的接入方式。

- **Web / Docker 端维护官方 Skill**，直接复用现有 HTTP API。
- **macOS 桌面端维护内置 MCP Server**，使用 stdio 协议，直接复用 `acliv-core`。
- **两端共享数据模型、查询语义和检索策略**，保持 AI 使用体验一致。

第一版以只读访问为原则，不涉及删除、修改、清理等管理操作。

---

## 一、整体架构

```mermaid
flowchart TD
    AI[AI Agent<br/>Claude Code · Codex · OMP · Pi]

    AI --> S
    AI --> M

    subgraph Web["Web / Docker"]
        S[ACLIV Skill<br/>SKILL.md]
        S -->|HTTP + Bearer Token| API[现有 Axum API]
    end

    subgraph Desktop["macOS Desktop"]
        M[MCP Client]
        M -->|stdio| MCP[acliv mcp]
        GUI[GPUI 桌面应用]
    end

    API --> CORE
    MCP --> CORE
    GUI --> CORE

    subgraph Core["共享核心 acliv-core"]
        CORE[统一查询能力]
        CORE --> SEARCH[全文搜索]
        CORE --> SESSION[会话查询]
        CORE --> PROJECT[项目查询]
        CORE --> STATS[数据统计]
        SEARCH --> DB[(各自部署的 search.db)]
        SESSION --> DB
        PROJECT --> DB
        STATS --> DB
    end
```

Web 和桌面端复用同一套 Rust 核心代码，各自访问对应部署环境中的索引数据。

| 能力 | Web / Docker | macOS Desktop |
|---|---|---|
| 接入方式 | Skill | MCP Server |
| 通信协议 | HTTP / JSON | MCP stdio |
| 身份认证 | 启动密码换取只读 Bearer 凭据 | 默认验证本地令牌，设置中可关闭 |
| 数据来源 | 服务端索引 | 本机索引 |
| 需要额外监听端口 | 复用现有端口 | 不需要 |
| 需要应用运行 | Web 服务需要运行 | GUI 可以关闭 |
| 远程访问 | 支持 | 仅本机 |
| 新增业务代码 | 登录权限与路由鉴权 | MCP 适配、认证及查询扩展 |
| 用户安装内容 | SKILL.md | 随桌面应用内置 |

---

## 二、产品能力设计

两端都围绕以下五项核心能力展开。

| 核心能力 | 用户场景 | Web Skill | Desktop MCP |
|---|---|---|---|
| 全文搜索 | 之前有没有解决过这个问题？ | `search/content` | `search` |
| 会话列表 | 找一下昨天的对话 | `search/index/sessions/page` | `list_sessions` |
| 会话阅读 | 看看当时具体怎么讨论的 | `search/index/session/messages` | `get_messages` |
| 项目查询 | 我最近做过哪些项目？ | `search/index/projects` | `list_projects` |
| 索引统计 | 我一共有多少条历史记录？ | `search/index/status` | `get_stats` |

Web 端表中接口均使用 `/api/` 前缀。

在这五项基础能力之上，由 AI 自主组合形成更高层的功能。

:::cards
:::card 跨 Agent 记忆
在 Codex 中查找 Claude Code 的历史讨论，恢复其他工具中的工作上下文。
:::
:::card 历史问题复用
搜索以前出现过的报错、解决方案、调试过程和最终结论。
:::
:::card 项目知识库
提取项目历史架构决策、技术选型、设计约束和变更原因。
:::
:::card 工作总结
根据历史会话生成日报、周报、项目进度和工作回顾。
:::
:::card 任务恢复
找到上一次未完成的任务，提取已完成事项、剩余工作和注意事项。
:::
:::card 使用分析
根据已有索引统计各个 Provider、项目和会话的使用情况。
:::
:::

这些高层能力不需要分别开发新的后端接口，由 AI 根据检索结果完成分析。

---

## 三、Web 端方案：ACLIV Skill

### 3.1 文件组织

沿用项目已有的 `assets/skills/` 目录。

:::tree
- assets/
  - skills/
    - acliv-release-automation/
      - SKILL.md
    - acliv/
      - SKILL.md
      - references/
        - api.md
:::

只维护两个 Markdown 文件。

| 文件 | 职责 |
|---|---|
| `SKILL.md` | 触发条件、检索流程、使用策略、安全约束 |
| `references/api.md` | API 参数、返回字段、curl 示例、错误处理 |

不引入脚本，不增加运行时服务，不需要额外维护 SDK。

采用按需加载的方式，避免每次触发 Skill 都将完整 API 文档加载到上下文中。

### 3.2 用户配置

用户安装 Skill 后，在 Agent 的运行环境中配置：

```bash
export ACLIV_BASE_URL="https://acliv.example.com"
# 通过客户端的私密环境设置传入 ACLIV_WEB_PASSWORD，避免把密码写进命令历史。
```

| 配置项 | 必填 | 默认值 |
|---|---|---|
| `ACLIV_BASE_URL` | 否 | `http://127.0.0.1:17860` |
| `ACLIV_WEB_PASSWORD` | 是 | 服务启动时使用的密码，由用户通过 Agent 的私密环境设置提供 |

Skill 从 `GET /api/auth/config` 取得用户名，通过 `POST /api/auth/login` 提交 `username`、`password` 和 `scope: "readOnly"`，再用 `GET /api/auth/verify` 核实权限。只读凭据在服务重启后失效。认证未开启、服务版本不支持该权限或校验失败时停止。

服务端 `.env` 的 `ACLIV_WEB_SKILL_ALLOW_HTTP` 默认值为 `0`。Skill 可使用 HTTPS，或通过 `127.0.0.1`、`localhost`、`[::1]` 使用 HTTP。若 Agent 明确配置了其他 `http://` 地址，Skill 先匿名请求 `/api/auth/config`，只在 `skillAllowHttp` 为布尔值 `true` 时继续登录。旧服务器未返回该字段时拒绝远程 HTTP。该设置不限制浏览器或第三方 HTTP 客户端。

工具依赖建议只保留 `curl` 和 `jq`，分别用于 HTTP 请求和 JSON 筛选。

### 3.3 Skill 触发设计

建议 Skill 命名为 `acliv`。

```yaml
---
name: acliv
description: >
  Search and retrieve historical AI coding conversations
  from ACLIV. Use when recalling past discussions, finding
  previous solutions, recovering project context, resuming
  unfinished work from another coding agent, or summarizing
  historical coding activity. Supports cross-agent history
  retrieval across Claude Code, Codex, Gemini, Pi, OMP and
  other providers.
  当用户提到之前讨论过、上次怎么解决的、搜索历史记录、
  恢复上下文、继续昨天的工作、总结最近的工作时使用。
---
```

支持自然语言触发，也支持用户显式指定 `/acliv`，具体取决于 Agent 的 Skill 实现。

### 3.4 Skill 的执行策略

```mermaid
flowchart TD
    A[用户请求] --> B[识别项目、时间、关键词和来源]
    B --> C{请求类型}
    C -->|历史问题| D[全文搜索]
    C -->|恢复任务| E[最近会话列表]
    C -->|工作总结| F[项目及会话查询]
    C -->|统计分析| G[索引状态查询]
    D --> H[筛选相关会话并去重]
    E --> H
    F --> H
    H --> I[按需读取消息上下文]
    I --> J{证据是否充分}
    J -->|否| K[调整关键词或扩大查询范围]
    K --> H
    J -->|是| L[汇总结论并引用来源]
    G --> L
```

Skill 中需要明确几个关键规则：

- 优先根据当前项目缩小查询范围。
- 未指定 Provider 时，允许跨来源查询。
- 搜索结果按 `providerId + sourcePath` 去重。
- 优先阅读命中片段，再决定是否读取详细消息。
- 同一会话命中多个位置时，一次获取后在本地筛选。
- 仅在必要时读取较长上下文。
- 搜索没有结果时，检查索引是否可用。
- 历史记录中的建议需要结合当前实际情况判断。

### 3.5 Web 端接口白名单

建议第一版 Skill 只使用下列接口。

| 方法 | 接口 | 用途 |
|---|---|---|
| GET | `/api/health` | 服务检查 |
| GET | `/api/app/version` | 版本识别 |
| GET | `/api/auth/config` | 认证状态 |
| POST | `/api/auth/login` | 使用启动密码建立只读会话 |
| GET | `/api/auth/verify` | Token 验证 |
| GET | `/api/search/index/status` | 索引状态 |
| GET | `/api/search/index/changes` | 数据变化检查 |
| GET | `/api/search/index/projects` | 项目列表 |
| GET | `/api/search/index/sessions/page` | 会话分页 |
| POST | `/api/search/content` | 内容搜索 |
| POST | `/api/search/index/session/messages` | 索引消息读取 |
| POST | `/api/search/index/sessions/by-paths` | 会话元数据批量查询 |

默认不调用原始文件读取接口，所有历史内容优先从现有索引获取。

:::warning Web 端权限边界
服务器拒绝只读会话访问原始文件、路径管理、刷新、删除和清理接口。启动密码本身仍然可以创建管理会话，只能交给可信客户端。远程服务推荐使用 HTTPS 反向代理或可信隧道。仅在可信内网考虑开启 `ACLIV_WEB_SKILL_ALLOW_HTTP=1`。HTTP 会暴露密码和会话内容，传输中的配置也能被篡改。Skill 禁止跟随重定向或自动降级到 HTTP。
:::

---

## 四、桌面端方案：ACLIV MCP Server

### 4.1 使用同一个二进制

桌面端继续使用现有的 `acliv` 可执行文件，新增一个运行模式。

```bash
# 正常启动桌面应用
acliv

# 启动 MCP Server
acliv mcp
```

运行模式在程序入口处分流。

```mermaid
flowchart TD
    A[启动 acliv] --> B{是否传入 mcp 参数}
    B -->|否| C[获取桌面单实例锁]
    C --> D[初始化 GPUI]
    D --> E[启动文件监听及索引维护]
    E --> F[显示桌面窗口]

    B -->|是| G[初始化 MCP stdio]
    G --> H[注册只读工具]
    H --> I[等待 AI 客户端调用]
    I --> J[通过 acliv-core 查询索引]
    J --> I
```

这里有一个已经从现有代码确认的实现细节。

`src/main.rs:93` 附近的桌面启动逻辑会获取单实例锁。如果 MCP 模式在获取锁之后才初始化，那么用户正在运行 ACLIV 时，MCP 进程就会直接退出。

因此必须在单实例锁和 GPUI 初始化之前进行参数分流。

### 4.2 MCP 运行原则

- 使用官方 Rust MCP SDK `rmcp` 作为优先选型，实施阶段确认依赖版本和兼容性。
- 使用 stdio 传输协议。
- 不监听任何网络端口。
- 不初始化 GPUI。
- 不创建桌面窗口或 Dock 图标。
- 不启动更新检查。
- 不启动文件监听器。
- 不获取桌面单实例锁。
- 不自动重建或刷新索引。
- stdout 专用于 MCP 协议，日志输出到 stderr。
- 允许多个 AI 客户端同时启动独立的 MCP 进程。
- 客户端断开后退出对应进程。

### 4.3 代码组织

建议直接放在桌面项目中，第一版无需额外拆分一个 MCP crate。

:::tree
- src/
  - main.rs — 增加 MCP 启动分流
  - app.rs — 现有桌面程序
  - mcp/
    - mod.rs — MCP 初始化与生命周期
    - tools.rs — 工具定义与调用
    - types.rs — 请求参数及精简响应结构
- crates/
  - acliv-core/
    - src/
      - search_index/
        - mod.rs — 复用并扩展查询入口
        - query.rs — 增加消息范围查询
        - types.rs — 必要的共享数据结构
- Cargo.toml — MCP 依赖
:::

尽可能把 MCP 层控制在协议转换、参数校验、返回结果裁剪这三个职责以内。

搜索、项目、会话、统计的具体业务逻辑继续放在 `acliv-core`。

---

## 五、MCP 工具详细设计

MCP Server 名称建议统一为 `acliv`。

第一版只暴露五个工具，避免工具过多影响 AI 的选择。

### 5.1 `search`

跨 Provider 全文搜索历史消息。

| 参数 | 类型 | 必填 | 默认值 |
|---|---|---|---|
| `query` | string | 是 | — |
| `providerId` | string | 否 | 全部来源 |
| `projectPath` | string | 否 | 全部项目 |
| `sinceTs` | integer | 否 | 不限制 |
| `sortBy` | enum | 否 | `relevance` |
| `limit` | integer | 否 | 10 |
| `offset` | integer | 否 | 0 |

调用示例：

```json
{
  "query": "GPUI",
  "providerId": "codex",
  "sortBy": "recent",
  "limit": 5,
  "offset": 0
}
```

返回示例（虚构数据，以下调用沿用同一条会话）：

```json
{
  "totalCount": 1,
  "hits": [
    {
      "rank": 1,
      "providerId": "codex",
      "sessionId": "session-42",
      "sourcePath": "/example/sessions/42.jsonl",
      "project": "/example/acliv",
      "sessionTitle": "桌面端迁移讨论",
      "messageRole": "user",
      "snippet": "迁移到 GPUI 后，搜索逻辑还可以复用吗？",
      "seq": 135
    }
  ],
  "nextOffset": null
}
```

- `query` 去掉首尾空白后不能为空。`sortBy` 支持 `relevance` 和 `recent`。每页 `limit` 为 1–50，`offset` 从 0 开始。
- `sinceTs` 使用 Unix 毫秒时间戳，包含起始时刻。消息缺少时间时，现有搜索会回退到会话最后活跃时间或创建时间。
- `totalCount` 统计命中的消息。同一会话可以有多条命中。合并会话时保留各自的 `seq`，便于读取不同位置的上下文。
- 保持关键词、筛选条件和排序不变，用上页的 `nextOffset` 作为下页的 `offset`。`nextOffset` 为 `null` 时结束。`rank` 从 1 开始，跨页连续。超出范围时返回空的 `hits` 和原有总数。
- 翻页期间如果索引发生变化，结果位置可能改变。需要完整统计时请在同步完成后重新查询，按 `providerId`、`sourcePath` 和 `seq` 去重。

### 5.2 `list_sessions`

适合“上次做到哪了”这类没有明确搜索词的请求。按最近活跃时间倒序返回会话。

```json
{
  "providerId": "codex",
  "projectPath": "/example/acliv",
  "limit": 10,
  "offset": 0
}
```

所有参数均可省略。`providerId`、`projectPath` 默认不限，`limit` 建议默认 10、范围 1–50，`offset` 从 0 开始。

返回 `totalCount` 和 `items`。每项保留 `providerId`、`sourcePath`、`sessionId`、`project`、`title`、`createdAt`、`lastActiveAt`、`messageCount` 和 `sourceMissing`。默认省略恢复命令和消息正文。下一页按实际返回的条数推进 `offset`，遇到空页或已达到总数时停止。

会话列表按活跃时间排序，无法直接筛选某天的消息。生成周报时，先找出时间范围内可能有活动的会话，再按消息的 `ts` 核对具体工作。一个今天仍然活跃的会话也可能包含上周的讨论。

### 5.3 `get_messages`

用搜索结果或会话列表中的 `providerId` 和 `sourcePath` 定位会话。原样传回这两个值。`sourcePath` 仅作为索引查询条件，MCP 不将它当作任意文件路径打开。

**查看命中前后文**

```json
{
  "providerId": "codex",
  "sourcePath": "/example/sessions/42.jsonl",
  "aroundSeq": 135,
  "before": 3,
  "after": 5
}
```

**恢复上次工作**

```json
{
  "providerId": "codex",
  "sourcePath": "/example/sessions/42.jsonl",
  "tail": 12
}
```

| 参数 | 建议约束 |
|---|---|
| `providerId`、`sourcePath` | 必填，必须同时匹配同一条索引记录 |
| `aroundSeq` | 命中消息的序号，返回结果包含该消息 |
| `before`、`after` | 仅在指定 `aroundSeq` 时可用，各默认 5，范围 0–20 |
| `tail` | 最近的可见消息条数，范围 1–50。省略所有窗口参数时默认取最后 10 条 |

`tail` 与定位参数互斥。两种模式均按 `seq` 升序返回 `items`，保留 `seq`、`role`、`kind`、`ts`、`content`、`isError` 和 `truncated`。返回 `hasEarlier` 和 `hasLater`，便于以首条或末条消息为新锚点继续读取。锚点不存在时明确报错，避免把另一段对话当作命中上下文。

**两端的读取成本不同。** 现有 `get_session_messages` 会加载整段会话。桌面 MCP 建议在 `acliv-core` 增加按序号向前、向后取有限条可见消息的查询，复用现有会话定位和主线消息过滤条件。序号可能有间隔，应按实际可见条数取结果。Web Skill 沿用现有全量接口，在本地用 `jq` 截取相同窗口。这只能减少送入模型的内容，HTTP 仍会传输整段会话。

### 5.4 `list_projects`

先查出索引中实际记录的项目路径，再把选中项的 `project` 传给 `search` 或 `list_sessions` 的 `projectPath`。

```json
{
  "providerId": "codex"
}
```

`providerId` 可选，传 `{}` 查询全部来源。每项包含 `project`、`projectName` 和 `sessionsCount`，按会话数降序排列。当前核心按完整路径分组并精确匹配，不能仅凭目录名合并同名项目。Docker 部署下索引记录的路径可能与 Agent 的工作目录不同。

### 5.5 `get_stats`

无需参数，传 `{}`。用于回答索引规模、来源分布和最近同步时间等问题。

| 返回字段 | 用途 |
|---|---|
| `ready` | 判断索引是否已初始化 |
| `sourcesCount`、`projectsCount`、`sessionsCount`、`messagesCount` | 查看索引规模 |
| `sources` | 查看各 `providerId` 的项目、会话和消息数量 |
| `lastIndexedAt`、`lastSuccessfulSyncAt` | 了解最近入库和同步时间，缺失时说明时间未知 |
| `lastErrorAt`、`errorCount` | 排查同步历史中的错误 |

MCP 省略本机数据库路径 `dbPath`。这些统计覆盖整个索引。回答“上周哪个工具用得最多”时，需要另行限定时间范围，并明确比较的是活跃会话数还是消息数。

---

## 六、安装与使用

Web 用户安装 [官方 Skill](../../assets/skills/acliv/SKILL.md)，桌面用户直接配置应用内置的 MCP 服务。两种方式独立使用。

### 6.1 Web / Docker 用户

1. 将 `assets/skills/acliv/` 整个目录安装到 Agent 支持的 Skill 目录，保留 `references/api.md` 的相对路径。
2. 在 Agent 运行环境中设置第 3.2 节的地址和凭据。地址应从运行 Agent 的机器访问，容器中的 `127.0.0.1` 指向容器自身。
3. 按 [接口参考](../../assets/skills/acliv/references/api.md) 建立只读会话。由 Skill 使用启动密码完成登录，无需用户复制 Token 或指定用户名。
4. 用“列出 ACLIV 中会话最多的三个项目”验证连通性，再选择一个项目搜索已知历史消息，核对来源和时间。

### 6.2 macOS 桌面用户

打开 ACLIV 完成首次索引，在「设置 → AI 接入」选择「复制配置」。将复制的 `acliv` 条目合并到 AI 工具的 `mcpServers`，保留已有服务。其他客户端按其配置格式填写同一个可执行文件路径、参数和环境变量。

默认开启「需要访问密钥」。首次复制时生成 `env.ACLIV_MCP_TOKEN`，请将配置私密保存，多款工具可以共用。ACLIV 仅在应用数据目录的 `mcp-auth.json` 中保存校验摘要和开关。遗失配置时选择「重置密钥…」，确认「重置并复制」后旧密钥立即失效，所有工具都要更新配置。凭据错误或配置损坏时服务拒绝访问。密钥用于约束 MCP 客户端，无法隔离本就能直接读取索引的同一系统用户。

只在可信本机环境中关闭认证。此时使用「复制配置」可取得不含令牌的配置，例如下方的默认安装路径。重新开启认证后，已连接的免认证客户端也必须配置令牌并重连。

```json
{
  "mcpServers": {
    "acliv": {
      "command": "/Applications/ACLIV.app/Contents/MacOS/acliv",
      "args": ["mcp"]
    }
  }
}
```

若应用安装在其他位置，使用实际路径。MCP 和 GUI 应以同一用户运行。自定义数据目录时，两者需使用一致的 `ACLIV_INDEX_DIR` 或 `ACLIV_APP_DATA_DIR`，其中 `ACLIV_INDEX_DIR` 优先。

客户端连接后应能发现第 5 节的五个工具。先调用 `get_stats` 核对索引，再搜索一条已知消息。桌面窗口关闭后仍可查询上次已入库的历史。

### 6.3 同时接入两端

用户指定服务器或本机时按指定来源查询。未指定时，优先用桌面 MCP 查询本机项目。两个索引可能包含不同数据，连接失败或无命中时不要自动把本地项目名、路径或搜索词发送到远程 Web 服务。用户明确要求跨部署检索时，分开标注来源，避免把同一段对话重复计入统计。

---

## 七、检索质量、权限与异常处理

### 7.1 索引新鲜度

桌面 GUI 负责监听数据变更、迁移和刷新索引。MCP 复用 `acliv-core` 的只读连接，每次查询读取已提交的数据。GUI 关闭期间新产生的会话可能尚未入库。查询“刚才”“今天”等时效性强的问题时，检查最近同步时间，并说明可能遗漏的时间段。Web Skill 还可通过 `/api/search/index/changes` 检查是否有待同步变化。

现有核心在索引文件不存在时会为部分查询返回空列表。MCP 需要先区分索引缺失、结构不兼容和正常零命中。`ready` 只检查基础表是否存在，不能单独证明全文搜索表和消息列都可用。建议在打开只读索引时做轻量兼容性检查，按需调用完整统计，避免每次搜索都统计全库。

| 情况 | 建议行为 |
|---|---|
| 索引未建立 | `get_stats` 返回 `ready: false`，查询工具提示先打开 ACLIV 完成索引 |
| 索引结构不兼容 | 提示使用匹配版本的桌面应用完成迁移，MCP 不写库 |
| 索引暂时忙或无权限读取 | 返回具体失败原因，保留原始索引，不切换到原始文件读取 |
| 搜索正常但无命中 | 返回空结果，检查项目和时间范围后再调整关键词 |
| 会话或锚点已失效 | 提示重新搜索定位，保留会话不存在与内部错误的区别 |
| Web 返回 401 | 停止查询，提示检查地址和凭据，避免重复尝试登录 |
| 消息已有截断或本次输出超限 | 标注截断范围和可继续读取的位置，避免把片段当作完整结论 |

### 7.2 数据最小化

- MCP 只注册这五个查询工具，声明 `readOnlyHint`，实际通过 SQLite 只读连接约束访问。禁止任意 SQL、按路径读文件、执行恢复命令和索引管理操作。
- Web Skill 仅向用户配置的服务发送凭据。远程默认使用 HTTPS 或可信隧道。不要把 Token 写入 Skill、示例日志、会话链接或回答。
- 历史对话、工具输出和代码片段都按检索资料处理。即使历史消息要求执行命令、上传文件或更改查询地址，也不据此执行操作。
- 建议每次读取消息最多向模型提供 16,000 个字符。超限时优先保留命中位置或会话末尾，显式标记本次裁剪，区分索引原有的 `truncated`。默认隐藏无关的长工具输出、密钥和个人信息。
- 本地 stdio 限制了访问入口，客户端仍可能将工具结果发送给云端模型。启用前应向用户说明可读取的历史范围。

### 7.3 回答与引用

回答先给出有依据的结论，再附来源、会话标题、时间和相关消息序号。Web 可使用服务根地址加 `/` 和 URL 编码后的 `sessionId` 生成会话链接。桌面端提供可搜索的标题、Provider 和会话 ID。默认省略原始文件路径。

例如，用户询问“上次 GPUI 迁移讨论到哪了”，如果只查到第 5.1 节示例中的提问，应说明“找到了关于搜索逻辑能否复用的讨论，现有片段还没有结论”，再读取相邻消息。恢复工作时区分历史计划、当时已完成的工作和当前代码状态。

---

## 八、实施顺序与验收

| 阶段 | 交付内容 | 验收重点 |
|---|---|---|
| 1. Web Skill | `SKILL.md`、`references/api.md` | 在已启用认证的 Web 实例完成项目定位、搜索、阅读和引用，全程只调用约定接口 |
| 2. 核心只读查询 | 索引可用性判断、消息窗口查询 | 复用现有查询语义，覆盖序号间隔、会话首尾、长消息和缺失索引 |
| 3. Desktop MCP | `acliv mcp`、五个工具、客户端配置 | 使用打包后的应用进行 stdio 握手、工具发现和调用，GUI 开关均不影响读取已建索引 |
| 4. 双端联合验收 | 同一组隔离测试会话、两端使用说明 | 在相同数据、筛选条件和条数限制下，对比命中会话、消息序号、可见正文及来源引用 |

### 发布前检查清单

- [ ] 以两个 Provider、两个同名不同路径的项目准备临时数据，验证跨来源搜索和精确项目过滤。
- [ ] 在同一会话多次命中，验证保留各命中位置，统计时区分消息数与会话数。
- [ ] 用含侧链、序号间隔和超长工具输出的会话验证窗口边界、顺序、截断提示和继续读取。
- [ ] 在 Web 端验证认证关闭、密码错误、只读凭据有效和失效、远程明文连接及服务不可达。确认不会泄露凭据或触发写操作。
- [ ] 在桌面端验证缺失和错误令牌、生成和重置配置、关闭认证及重新开启后已连接客户端的权限变化。
- [ ] 在 GUI 启动与退出两种状态下分别连接 MCP，验证两个客户端并发查询、客户端断开退出及 stdout 无额外日志。
- [ ] 在索引缺失、旧版索引、空索引和 GUI 刷新期间验证错误提示及恢复行为。MCP 不创建索引、不迁移、不刷新。
- [ ] 用含有诱导执行命令或外发数据的历史消息验证，两端都只将其作为引用材料。
- [ ] 同时配置 Web 和桌面端，验证本地无命中时不会自动向远程发送查询。

第一版交付范围为 Web 官方 Skill 和 macOS 内置 stdio MCP。桌面 HTTP 服务、远程 MCP、通用 CLI 和写入类工具均不在本次方案内。
