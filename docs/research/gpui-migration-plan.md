# acliv 迁移到 GPUI 实施方案（分模块）

调研日期：2026-12-24

状态：实施中（Wave 1 公共核心与构建适配已完成；Wave 0 原型已扩展为覆盖桌面端主要功能的 GPUI 应用，记录见 §6.2–6.3；2026-12-25 已补齐语言切换、清理日历/候选详情/结果详情、图标统一、搜索命中高亮、面板布局、系统语言检测与进程单实例锁，见 §6.7）。当前功能的“明确不做 / 接受降级 / 延后硬门禁 / 未实现待确认项”以 §6.8 为准；功能项待确认已全部关闭，主要缺口只剩发布验收（干净机器安装/升级/卸载、更新回滚、Windows 开发验证、IME、可访问性、性能与视觉基线、NOTICE）。

范围：桌面端从 Tauri + Svelte 迁移到 GPUI（Rust 原生 UI）；Web 模式保留现有 Svelte + Axum 实现，不迁到 GPUI WASM。

相关背景见本仓库现状：`src/App.svelte`、`src/lib/api.ts`、`src-tauri/src/`、`src-tauri/web/src/main.rs`、`deploy/`。

阅读顺序：§1 结论 / 范围 / 成功标准 / 不可实现项 → §2 现状基线 → §3 目标结构与协作模型（状态、数据隔离、feature 边界、组件策略）→ §4–5 模块与专项设计 → §6 分批迁移计划（含 Wave 0 纵向原型）→ §7 测试验收 → §8 风险与停止条件 → §9 决策记录 → §10 附录 → §11 跨模块前置检查。

## 1. 结论与边界

- 迁移只覆盖**桌面端**：GPUI 应用替换 Tauri 壳和 `src/App.svelte` 桌面 UI；Rust 会话解析、搜索索引、路径解析、终端启动逻辑复用。
- **Web 模式运行行为、API 与用户部署方式不变**：`src-tauri/web` 的 Axum 服务、登录鉴权、`/api` 路由、Docker 镜像使用方式继续保留；Svelte 前端只保留 Web 端所需逻辑。GPUI 的 WASM 支持当前为 showcase 级别，不纳入本方案。引入 workspace 后 Docker/CI/脚本的内部构建路径需在 Wave 1 一并调整（§3.5、§10.5）。
- 共享 Rust 核心仍被桌面端和 Web 端共同编译，核心层必须保持框架无关；桌面专属模块用 Cargo feature 隔离（§3.3）。
- 迁移采用**并行开发、最后切换**：在功能对齐并通过验收前保留 Tauri 桌面版，GPUI 版以独立二进制/测试渠道并行构建，不做一次性替换。**并行期间两套版本必须隔离数据目录，禁止同时写同一份索引/配置（§3.2）。**
- **旧版关系从简（用户确认）**：新 GPUI 桌面版与旧 Tauri 版不建立升级/兼容关系。旧用户直接卸载 Tauri 版、安装 GPUI 版；新版不检测旧安装、不导入旧数据、不做 Tauri 自动更新兼容。旧 Tauri 更新源冻结在最后一个 Tauri 版本，不向旧版推送 GPUI 产物；旧 Tauri 的数据目录沿用核心数据路径（`search.db`/`config.json`）继续可用，旧 WebView 数据不保留。

### 1.1 Web 端与桌面端范围划分（已确认：全量功能，不简化、不缺项）

原则：

- 桌面端 GPUI **必须完整覆盖现有桌面端功能**；Web 端 Svelte **必须完整覆盖现有 Web 端功能**；两端各自已有功能不删减、不简化。
- 迁移后 `src/`（Svelte + Vite）**只作为拆分后的 Web 端前端**，不再承载桌面端 UI；Web 构建产物仍由 `src-tauri/web`（迁为 `crates/acliv-web`）服务并按现有 Docker 方式部署。
- 桌面端不承担 Web 专属能力；Web 端不承担桌面专属能力；两端共有能力两端都保留。
- 日志/调试/开发体验类优化（如消息数预热）不改变用户可见功能，但桌面端现有行为保留。
- **非功能性改动最小化**：除迁移必需外不改现有约定——沿用 bundle identifier `com.aicli.historyviewer`、应用/可执行名 `acliv`、应用数据目录（`acliv`）、`config.json` 结构、`search.db` 路径与 schema、provider 命令/接口语义；不顺手重命名或重组无关模块。

#### 1.1.1 两端共有功能（桌面 GPUI 与 Web Svelte 都必须具备）

| 模块 | 功能明细 | 现有参考 |
| --- | --- | --- |
| Provider 与会话浏览 | 全部 provider（Claude、Codex、Gemini、OpenClaw、OpenCode、Pi/omp、DSH、Hermes、ZCode 等）；source 切换与主/次来源分组；项目列表与排序；会话列表（最近活跃排序、**主列表一次加载上限 5000 条**、fork/分支/子代理、归档标识、摘要、会话 ID 显示开关、紧凑路径、首条 hover 预览；索引库列表每页 50） | `App.svelte:1297`、`api.ts`、`session_manager/` |
| 全文搜索 | 搜索弹窗；防抖 180ms；空查询显示最近 4 条会话；provider/project 过滤；时间范围（all/7d/30d/90d）；排序（相关度/最近）；默认 50 条结果；结果计数；片段/摘要展示；键盘上下循环选择/回车；命中跳转详情并高亮（当前为消息块级）；搜索失败回退元数据过滤 | `App.svelte` 搜索逻辑、`search_index/` |
| 会话详情 | 消息加载（优先索引、失败回退源文件）；消息分组、thinking、工具调用折叠、隐藏工具调用（**仅当前运行态，不持久化**）/仅看最终回答、显示过程详情（持久化）、时间戳显隐；进度锚点与悬停预览；复制恢复命令；删除会话（按现有 `canDeleteSession` 规则）；source missing/空态/错误态；详情滚动位置恢复（**`sessionStorage`，应用重启清空**） | `App.svelte` 详情区、`toolCalls.ts`、`session_manager/` |
| Markdown 与代码块 | 输入规范化；GFM 表格/列表/引用/任务列表/链接/图片；代码块语法高亮（含 powershell/dos 等现支持语言，屏蔽 html/css 规则）；代码语言标签与复制按钮；消息内链接新窗口打开 | `Markdown.svelte` |
| Mermaid | Mermaid 代码块渲染、失败 fallback、点击放大/缩放/平移/Esc（支持范围见 §1.2 限制项） | `Markdown.svelte` |
| 设置与索引 | 设置弹窗 6 个页签：general（语言、面板密度、紧凑路径、隐藏工具调用[运行态]、显示会话 ID）、overview（数据库路径、统计、来源统计、同步状态、同步/重建、进入清理）、cleanup、sessions（索引库分页/过滤/打开会话）、providers、about；索引状态轮询/刷新；索引导航 | `App.svelte:108-114` 及设置页模板 |
| 历史清理 | 预设/自定义时间范围、月历日期选择与键盘导航；provider/project 多选；清理模式（仅索引 / 同时删除核验过的本地文件）；扫描与失败提示；结果按 `both/index_only/local_only/unconfirmed` 分组、选择/全选/展开详情、归档标记、文件删除支持状态；二次确认；执行与结果/错误汇总 | `App.svelte` cleanup 逻辑与模板 |
| Provider 路径 | 路径列表、可读/不存在状态；来源标签（env/override/default）；复制路径；**文本编辑保存与重置**（Web 现有路由与 UI 都支持）；env 来源不可编辑规则 | `App.svelte` providers 页、`paths.rs` |
| 外观/交互 | dark/light 主题切换与持久化；中英切换；Toast（同步中/成功/失败）；弹窗遮罩/Esc/焦点；全局快捷键与键盘导航（§10.3）；侧栏宽度/折叠 | `App.svelte`、`app.css`、`i18n/` |
| 索引与数据 | `search.db` schema v3 不变；启动调用 `migrate_index_on_startup`；索引查询/清理/删除/同步语义不变；`provider` 原始数据只读 | `search_index/`、`paths.rs` |

#### 1.1.2 仅桌面端功能（GPUI 必须全部实现）

| 功能 | 现有实现 | GPUI 实施模块 |
| --- | --- | --- |
| 原生窗口 | 单窗口 1200×800，最小 800×600，标题与隐藏标题栏/Overlay、macOS traffic light 位置、窗口拖拽区域（`App.svelte:3642`） | M1/M13（D11 先验证复刻，不支持则标准标题栏并记录） |
| 桌面自动更新 | `updater.ts` + Tauri updater：检查 GitHub Release、显示版本/渠道/更新说明、下载进度、安装、relaunch；`App.svelte` about 页更新状态机 | M12/M14（首版按 D6 直接应用内替换更新） |
| 终端恢复 | `resume_targets` 发现已安装终端；默认终端与按 provider 记忆；选择终端并启动恢复命令；`terminal/` 各平台实现 | M5/M13（复用核心 `terminal/`） |
| 文件管理器 | 项目目录/Provider 路径在 Finder/Explorer 中打开（`open_in_file_explorer`，macOS/Windows） | M0.4/M3/M13 |
| 目录选择 | Provider 路径的“选择文件夹”原生对话框（`pick_provider_directory`） | M3/M13 |
| 实时文件监听 | `watcher.rs` 监听 provider 目录与 sidecar，批量同步索引并推送 `search-index-sync` 事件，UI 显示同步进度/刷新对应 source | M0.2/M9 |
| 桌面配置 | 主题、语言（`acliv:locale`）、来源、面板布局、侧栏、终端偏好、过程详情显示等原存 WebView localStorage；GPUI 改存 `acliv/ui-state.json`（D7 首版默认值）；详情滚动位置原存 `sessionStorage`（仅本次运行有效），GPUI 改为进程内状态，重启不保留 | M0.5/M1 |
| 启动流程差异 | 启动先刷新索引状态再加载会话；索引未就绪时后台预热消息数；同步失败回退扫描并显示 syncing toast | M4/M9 |
| 桌面版本信息 | runtime=`desktop`、channel=`desktop-release`、平台/架构 | M12 |
| 桌面删除/清理 | 与 Web 相同能力 + 桌面设备模式确认文案（`cleanup.confirm_device_desktop`） | M5/M10 |

#### 1.1.3 仅 Web 端功能（Svelte 保留，不在 GPUI 实现）

| 功能 | 现有实现 | 处理 |
| --- | --- | --- |
| 登录与鉴权 | `auth/config`、`auth/login`、`auth/verify`；用户名/密码；token 存 localStorage；401/session expired 处理与重新登录；`ACLIV_WEB_AUTH_ENABLED` 开关 | Svelte 原样保留，清理掉 Tauri 条件后仍完整工作 |
| HTTP API 与部署 | Axum `/api/*` 路由、鉴权中间件、静态 `dist` 服务、SPA shell、Docker/`install.sh` | API、行为与用户部署方式不变；Wave 1 改依赖核心 crate，并同步适配 Dockerfile/CI/脚本的 workspace 构建路径（§10.5）；Svelte 仅调用 HTTP adapter |
| 浏览器路由 | 初始路径 `/:session_id` 恢复详情；`pushState/replaceState`；`popstate` 前进后退；列表/详情路由切换 | Svelte 保留 |
| 轮询刷新 | 5 分钟定时静默刷新 + `hasSearchIndexChanges` + 手动同步/重建；无本地文件监听 | Svelte 保留 |
| Web 更新检查 | `/api/app/update-check` 比对 ghcr Docker 镜像（tag/digest/buildRef）；显示更新命令与“有/无/未知”状态，不自动安装 | Svelte 保留；服务端 `check_app_update` 保留 |
| Web 端路径说明 | providers 页文案“服务器上的会话文件夹”；不支持在服务器端打开目录/选择目录（只保留文本编辑、重置、复制） | Svelte 保留该差异 |
| Web 端清理提示 | 确认弹窗显示共享模式文案（`cleanup.shared_mode`）；仍可执行清理与文件删除（与服务端权限一致） | Svelte 保留 |
| Web 端窄屏适配 | `max-sm` / `max-md` 响应式布局、移动宽度下导航与弹窗布局 | Svelte 保留；桌面端窗口最小 800×600 不需要 |

#### 1.1.4 平台范围（2026-12-24 已确认）

- **macOS：仅 Apple Silicon（arm64），最低系统版本 macOS 15 Sequoia**（按项目要求设定；Apple Silicon 从 macOS 11 起支持，GPUI/Zed 当前要求 macOS 12+，项目下限取 15）。**取消 Intel x64 构建机与 x64 产物。**
- **Windows x64：实现全部桌面功能并通过开发构建/测试验证，但本轮不构建 Windows 安装包、不发布 Windows 桌面产物**（无 MSI/NSIS/安装器/Windows 更新链路）。
- **Linux：仅 Web（Docker）**，不提供 Linux 原生桌面（D3）。
- 桌面端支持的 provider 清单、删除/清理限制与 Web 端一致（按现有 `canDeleteSession` 等规则）。

### 1.2 无法完整实现或不能保证的项（必须明确）

在"不简化、不做某些功能"的前提下，下列项无法由纯原生 GPUI 完整复刻；已逐项确认处理方式如下（均为最终结论）：

| 项 | 现状 | 原生 GPUI 限制 | 处理结论 |
| --- | --- | --- | --- |
| 1. 样式逐像素一致 | WebView 精确渲染 `app.css` / Tailwind | 无 CSS/DOM；`backdrop-blur`、原生 `<select>`、滚动条、`dialog` 顶层、动画时序、字体光栅化/排版不同 | 已按 D1 接受高保真 L1 并维护允许差异清单；要求逐像素一致则只能保留 WebView |
| 2. **Mermaid 与 mermaid.js 全类型/逐像素一致** | `mermaid.js` 支持全部官方图类型且样式由 mermaid 主题控制 | 原生路线使用 `mermaid-rs-renderer`（Zed、`gpui-kit-markdown-extras` 同源）只覆盖 Zed 当前支持的图类型，布局/字体/主题与 mermaid.js 不一致 | **已确认：与 Zed 的解析/渲染保持一致**（已验证）；不要求覆盖 mermaid.js 全类型或逐像素一致；未支持图类型按 Zed 行为 fallback 显示源码 |
| 3. Markdown 内联 HTML 完整行为 | `marked` 允许 HTML，`DOMPurify` 清洗后用浏览器渲染（任意内联样式、嵌入 SVG、`details` 等） | 原生只能渲染 HTML 结构子集（`html5ever` → 段落/列表/表格/图片等），不做通用 CSS 布局/脚本 | **已确认：可接受，尽力渲染、能做多少做多少**；参考 Wake 的渲染组织与 Zed 的 HTML 子集，不支持部分降级为文本/剥离并记录差异，不引入 WebView |
| 4. 旧 Tauri 用户关系（仅 macOS） | Tauri updater 按固定清单/签名/产物格式更新 | 新旧安装器/更新源互不兼容 | **已确认（从简）**：新 GPUI 版与旧 Tauri 版不建立兼容/升级关系。旧用户直接卸载 Tauri 版、安装 GPUI 版；新版不检测旧安装、不自动卸载、不导入旧偏好、不保留旧 WebView 数据、不做回滚；旧 Tauri 的最后版本更新源保持冻结，不推送 GPUI 产物。核心数据（`acliv/config.json`、`acliv/search-index/search.db`）与框架无关，继续沿用。Windows 本轮不打包 |
| 5. 屏幕阅读器可访问性 | 现有桌面版承载于 WebView，HTML 语义/`aria-*` 可被系统辅助技术读取 | GPUI 基于 AccessKit，语义不会自动等价于 HTML，需要逐控件标注 role/name/state/action 并做平台验证 | **已确认：首版对齐现有桌面能力**——主要交互控件可读、可键盘操作、焦点管理正确，并做 macOS VoiceOver / Windows 讲述人抽验。**实施与验证放在最后阶段（Wave 7 收尾、发布前）**；Wave 2–6 只保留键盘路径与必要的 role/label 基础，不提前展开全量读屏适配 |
| 6. Linux 原生桌面 | 现有 Linux 仅 Web/Docker | 已确认 D3 不提供 | 不实现（属既定平台范围，不影响现有功能） |
| 7. Web 端任何功能 | Svelte 现有能力 | 不迁 GPUI Web；Svelte 全部保留 | 无功能缺失（仅清除 Tauri 分支与依赖） |
| 8. 桌面端字号/窗口 chrome 的平台原生差异 | Tauri 在 macOS/Windows 的原生标题栏与控件 | GPUI/Wayland/Win32 原生控件外观与系统版本有关；D11 验证复刻隐藏标题栏，否则标准标题栏 | 已确认 D11 回退方案；属外观差异非功能缺失 |

### 1.3 迁移目标与成功标准

- **迁移动机**：把桌面 UI 纳入 Rust 技术栈，减少 Tauri/WebView 体积与运行时开销，获得原生文本渲染、GPU 合成与大列表性能；同时保留 Web 端的既有交付形态。
- **预期收益（Wave 0 用数据证明）**：冷启动、常驻内存、万级消息会话打开/滚动、超长 Markdown 会话交互、安装包体积；相对现有 Tauri 桌面版的对比结论写入 Wave 0 报告。
- **成功标准**：
  1. 桌面功能与现有集合 100% 对齐（§1.1），不可实现项按 §1.2 处理；
  2. macOS arm64 可安装/卸载，更新失败可恢复上一 GPUI 版本；更新真实性由 minisign 保证，Developer ID 签名/公证不作为当前前提（见 §6.4、§6.8）；
  3. 性能达到 §7.3 量化目标；
  4. Web 端功能与部署回归通过；
  5. Wave 7 收尾可访问性抽验通过。
- **成本风险**：维护成本从“一套共享 Svelte UI”变为“GPUI 桌面 + Svelte Web 两套 UI”。若 Wave 0 纵向原型不能证明收益或无法达标，按 §8 停止条件重新评估（可停止在 Tauri + Svelte）。

## 2. 现有基线与迁移边界

### 2.1 规模统计

| 部分 | 位置 | 规模 | 迁移动作 |
| --- | --- | --- | --- |
| 桌面 Rust 核心 | `src-tauri/src/`（含 9 个 provider 文件） | 约 22.5k 行；113 个测试 | 复用，少量解耦改造 |
| Tauri 胶水 | `src-tauri/src/lib.rs`、`src-tauri/src/cmd.rs` | 69 + 451 行；23 个 command | 替换为 GPUI 适配层 |
| 文件监听 | `src-tauri/src/watcher.rs` | 650 行 | 事件出口解耦后复用 |
| 终端启动 | `src-tauri/src/terminal/` | 4 个文件约 761 行 | 复用；替换 1 处 `tauri::Url` |
| Web 服务端 | `src-tauri/web/src/main.rs` | 1322 行；3 个测试 | 不动；改为依赖核心 crate |
| Svelte 前端 | `src/` | 约 8.3k 行：`App.svelte` 5177、`api.ts` 872、`app.css` 740、`i18n` 642、4 个组件 535 | 桌面部分重写为 GPUI；Web 部分保留并清理 Tauri 分支 |
| 桌面发布 | `scripts/`、`.github/workflows/`、`src-tauri/tauri.conf.json` | macOS DMG + updater、Windows MSI/NSIS + updater | 仅 macOS arm64 重建为 GPUI 打包/更新流程；Windows 本轮不打包 |
| Web 部署 | `deploy/Dockerfile`、`deploy/install.sh`、`deploy/docker-entrypoint.sh` | Docker 镜像 | 运行行为与用户部署方式不变；Wave 1 适配 workspace 构建路径（`deploy/Dockerfile`、CI、版本脚本，见 §10.5） |

结论：**后端核心改动小，主要工作量在新增原生 UI 层。** 复用与改造边界见 §2.2；新增桌面 UI 对应前端约 8.3k 行 + 740 行 CSS。原估算 12k–20k 行偏乐观（WebView 原本承担文本选择、布局、IME、焦点等能力），当前估算 **18k–35k 行 Rust [INFERENCE]**，Wave 0 原型完成后复估：

| 模块 | 预计新增 Rust 代码 |
| --- | ---: |
| 应用骨架、主题、配置、i18n | 2k–4k |
| 侧栏、项目、会话列表 | 2k–3k |
| 消息详情与工具调用 | 3k–5k |
| Markdown、代码、Mermaid | 3k–6k |
| 搜索与定位 | 1k–2k |
| 设置与索引 | 2k–4k |
| 历史清理 | 2k–4k |
| 通用交互组件 | 1k–3k |
| 平台集成与更新 | 2k–4k |
| **合计** | **18k–35k** |

以上未计入测试、CI、打包脚本与原有核心重构。

### 2.2 现有 Tauri 耦合点

全仓扫描 `tauri` 引用后，核心代码与 Tauri 的耦合集中在：

| 文件 | 耦合 | 处理 |
| --- | --- | --- |
| `src-tauri/src/lib.rs` | Tauri builder、插件、command 注册、启动 watcher | 删除，GPUI 启动替代 |
| `src-tauri/src/cmd.rs` | `#[tauri::command]`、`tauri::async_runtime::spawn_blocking`、目录选择对话框 | 业务编排下沉到核心 API；GPUI 侧直接调用 |
| `src-tauri/src/watcher.rs` | `tauri::AppHandle`、`tauri::Emitter`、`search-index-sync` 事件 | 改为回调/通道，核心不再依赖 Tauri |
| `src-tauri/src/terminal/macos.rs:243` | `tauri::Url` 构造 `kooky://resume` 深链 | 改用 `url` crate 或等价 URL 编码 |
| `src-tauri/capabilities/default.json` | 窗口拖拽、dialog、updater、process 权限 | 随 Tauri 一起删除；GPUI 用平台 API |

其余 `paths.rs`、`session_manager/`、`search_index/`、`terminal/` 均为纯 Rust，无 Tauri 类型。

### 2.3 前端与桌面/Web 差异

- `src/lib/api.ts` 用 `BackendAdapter` 同时维护 Tauri `invoke`（`api.ts:549`）和 HTTP `/api`（`api.ts:593`），运行时按 `isTauriRuntime()` 选择（`api.ts:697`）。
- `App.svelte` 含大量 `isWebMode` 分支（登录、轮询、路由模式、更新检查、目录选择、终端、重命名等）。
- 桌面专属能力：目录选择、终端恢复、Finder/Explorer 打开、Tauri updater/relaunch、窗口拖拽、标题栏 Overlay。
- Web 专属能力：登录/token、HTTP 轮询、SPA 路由（push/replace）、docker image 更新检查。

**Web 服务端/运行时与 Tauri 的关系（已核实）**

- `src-tauri/web/Cargo.toml` 无 `tauri` 依赖，`src-tauri/web/src/main.rs` 无 `tauri` 引用；共享核心中只有 `watcher.rs` 与 `terminal/macos.rs` 引用 Tauri 类型，且 Web crate 不引入这两个模块 ⇒ **Web 服务端不依赖 Tauri**。
- Svelte 目前是桌面/Web 共用源码：`src/App.svelte:3`、`src/lib/api.ts:1`、`src/lib/updater.ts:1-2` 静态 import `@tauri-apps/*`，`updater.ts:94,116` 动态 import；`src/main.ts:8-13` 与 `api.ts:394` 在启动时检测 Tauri 全局变量。
- Web 运行时走 `webAdapter`（`api.ts:697`）；事件监听前有 `if (isWebMode) return;`（`App.svelte:881`），桌面专属命令不会在 Web 执行。`npm run build` 仅执行 Vite，不调用 Tauri CLI。
- 结论：Web 运行时本来就独立，只是构建产物包含 Tauri 分支；Wave 7 按 D5 清理为纯 Web 前端，不影响 Web 现有功能，也不是迁移前置条件。

迁移后：GPUI 桌面 = 原生能力 + 进程内核心调用；Svelte = Web-only 前端 + HTTP adapter。

## 3. 目标仓库结构

最终结构（迁移完成后）：

```text
.
├── Cargo.toml                  # workspace
├── crates/
│   ├── acliv-core/             # 框架无关核心库：paths / session_manager / search_index / 共享业务服务；
│   │                           # feature `desktop`：watcher / terminal（Web 不编译）
│   ├── acliv-desktop/          # 新 GPUI 桌面端：UI、platform（Finder/Explorer、目录选择、剪贴板）、配置、更新
│   └── acliv-web/              # 由 src-tauri/web 迁入（或保留原位置作为 member），依赖 acliv-core（不启用 desktop feature）
├── src/                        # Svelte，仅 Web 前端
├── src-tauri/src/bin/search-benchmark.rs  # Wave 1 改为依赖 acliv-core（去掉 #[path]）
├── deploy/                     # 用户部署方式与 docker-entrypoint 不变；Dockerfile 构建路径随 workspace 调整（§10.5）
├── scripts/                    # 拆分 desktop release 与 web build；适配 workspace
└── docs/
```

过渡期（Wave 1–7）：`src-tauri` 仍作为 workspace member 存在，提供旧 Tauri 桌面版；GPUI 桌面端在 `crates/acliv-desktop` 并行构建；切换完成后删除 Tauri 桌面壳、`tauri.conf.json`、capabilities 与 Tauri 相关 npm 依赖，`src-tauri/web` 迁到 `crates/acliv-web`（或保留路径）。

同类产品 Wake（Rust + GPUI，MIT）已采用 `wake-core` + `wake` 两 crate 工作区与本方案结构一致，且功能形态相近（会话列表、全文搜索、转录渲染、恢复终端、清理、i18n、主题），可作为实现参照（见 §10.4）。

`crates/acliv-desktop` 内部建议结构：

```text
crates/acliv-desktop/src/
├── main.rs                 # application 入口、gpui-kit 初始化、字体/主题/窗口
├── app.rs                  # Root view、全局状态挂载、弹窗栈、键盘路由
├── state/                  # 领域状态 Entity：sessions / index / search / cleanup / prefs / toast
├── views/
│   ├── sidebar.rs
│   ├── conversation_list.rs
│   ├── conversation_detail.rs
│   ├── markdown_view.rs
│   ├── mermaid_viewer.rs
│   ├── search_palette.rs
│   ├── settings_modal.rs
│   ├── cleanup_wizard.rs
│   ├── provider_paths.rs
│   └── dialogs.rs
├── platform/               # 目录选择、剪贴板、外部链接、文件管理器、终端
├── updater/                # 版本信息、更新检查与自更新（M12/M14；Sparkle 2 等方案见 M14）
├── config.rs               # 配置文件读写与 schema 版本
├── i18n.rs                 # en/zh 文案与替换规则
├── theme.rs                # 颜色/间距/字体 token
└── assets.rs               # 图标、品牌图片、内置字体
```

### 3.1 状态所有权与异步执行模型

```mermaid
flowchart TD
    Root[AppRoot]
    Root --> Prefs[PreferencesState]
    Root --> Sessions[SessionState]
    Root --> Detail[DetailState]
    Root --> Search[SearchState]
    Root --> Index[IndexState]
    Root --> Overlay[OverlayState]
    Overlay --> Cleanup[CleanupState]
    Overlay --> Update[UpdateState]
    Sessions --> Service[CoreService]
    Detail --> Service
    Search --> Service
    Index --> Service
    Cleanup --> Service
    Service --> Worker[后台阻塞任务]
    Worker --> Core[acliv-core]
    Watcher[文件监听] --> Events[索引事件通道]
    Events --> Index
    Index --> Sessions
    Index --> Detail
```

| 状态 Entity | 负责内容 |
| --- | --- |
| `AppRoot` | 应用生命周期、顶层布局、全局动作与快捷键分发 |
| `PreferencesState` | `ui-state.json` UI 偏好、语言、主题、侧栏/布局，持久化与变更通知 |
| `SessionState` | source、项目、主会话列表（5000）、当前选择、刷新与竞态丢弃；**会话定位不依赖已加载列表** |
| `DetailState` | 消息加载、消息块分组、滚动锚点、会话级缓存、删除/终端动作状态 |
| `SearchState` | 查询、过滤、结果、选中项、最近 4 条空查询、元数据回退 |
| `IndexState` | 索引状态、同步/重建任务、watcher 事件订阅与聚合 |
| `OverlayState` | 弹窗栈、焦点进入/归还、Toast 队列 |
| `CleanupState` | 筛选、扫描快照、候选项选择/展开、执行结果 |
| `UpdateState` | 版本信息、检查/下载/安装状态机（M12/M14） |

异步任务策略：

| 任务 | 策略 |
| --- | --- |
| 搜索 | 防抖 180ms；最新请求优先，丢弃过期结果；结果上限 50 |
| 会话消息加载 | 相同请求复用（对应 `messageLoadPromises`）；切换会话后丢弃旧结果；缓存会话级结果 |
| Markdown 解析 / 代码高亮 | 后台 executor，有界并发；优先可见消息；结果缓存（§5.1） |
| Mermaid 渲染 | 独立并发上限；按源码/主题缓存；支持取消待处理任务 |
| watcher 刷新 | 合并连续事件、串行写索引；事件带 phase/count/total/status/changedSources |
| 索引重建/同步 | 独占执行；明确运行态、进度与退出行为 |
| 删除与历史清理 | 防重复触发；提交后不得随意取消；失败可读 |
| 配置写入 | 合并频繁修改、原子替换；单实例内串行 |
| 更新下载/安装 | M14 规定状态机；失败保留上一可用版本（见 M14） |

**关键提醒**：取消 GPUI Task 不能可靠中断已经开始的同步 Rust 函数（SQLite 查询、文件扫描、Markdown 解析）。因此除了结果 token/丢弃机制，必须设置并发上限与优先级，避免快速切换超大会话时堆积无价值的后台计算。

### 3.2 并行版本与数据隔离（P0）

现状风险：

- `search_index/mod.rs` 的 `INDEX_WRITE_LOCK` 是**进程内** `Mutex`，无法协调两个独立应用进程。
- SQLite WAL 只能保证数据库层面并发读写，不能保证两个进程的扫描、删除、清理、配置更新等业务操作整体一致。
- `ACLIV_HOME` 同时影响 `paths.rs::home_dir()` 与 `app_data_dir()`，直接改它会导致开发版解析不到真实 provider 会话（`paths.rs:135`）。

策略：

| 运行模式 | 数据与行为 |
| --- | --- |
| Tauri 稳定版 | 使用现有默认数据目录；作为唯一写入者；`latest.json` 冻结在最后 Tauri 版本 |
| GPUI 开发版（debug/CI） | **必须隔离**应用数据目录；读取真实 provider 目录可以只读；破坏性操作（删除会话、清理文件）只能对复制出的 fixture 目录执行 |
| GPUI 测试/beta 版 | 独立应用数据目录；要求本机旧 Tauri 版已卸载或至少不在同时运行；不操作正式索引 |
| 真实数据验收 | 使用正式数据目录的受控副本（复制 `search.db`、provider 目录） |
| GPUI 正式版 | 接管默认数据目录；要求先卸载旧 Tauri 版；GPUI 自身保证单实例/单写入 |

实现约定：

- 新增可选环境变量 `ACLIV_APP_DATA_DIR`：仅覆盖 `app_data_dir()`（`config.json`、`search.db`、`ui-state.json` 所在位置），不影响 `home_dir()` 与 provider 默认路径；默认行为不变。`ACLIV_INDEX_DIR` 继续可用。开发/测试/CI 必须使用它（或临时 `HOME`）隔离。
- GPUI 增加进程级锁文件（数据目录下）防止两个 GPUI 实例同时写索引/配置；旧 Tauri 无法参与该锁，因此发布流程与文档要求**先卸载旧 Tauri 版再运行 GPUI 版**，并行期间不混用真实数据目录。
- 所有破坏性测试使用 fixture 副本；不得对真实 provider 目录跑删除/清理测试。

### 3.3 核心 crate 依赖边界

```mermaid
flowchart TD
    Desktop[acliv-desktop] --> UI[GPUI / GPUI Kit]
    Desktop --> Native[桌面 platform：Finder/Explorer、目录选择、剪贴板、配置、更新]
    Desktop --> Features[feature = desktop]
    Features --> Watcher[watcher]
    Features --> Terminal[terminal]
    Web[acliv-web] --> Axum[Axum / Auth / HTTP]
    Web --> Core[acliv-core]
    Desktop --> Core
    Core --> Paths[paths]
    Core --> Session[session_manager]
    Core --> Index[search_index]
    Core --> Service[共享业务服务与查询/删除/清理事务]
    Watcher --> Core
    Terminal --> Core
```

| 归属 | 内容 |
| --- | --- |
| `acliv-core` 默认能力 | provider 解析、SQLite 索引、历史清理、provider 路径配置、查询/删除/同步业务编排 |
| `acliv-core` feature `desktop` | `watcher`、`terminal`（含 macOS 终端启动；Web 不编译） |
| `acliv-desktop` | `open_in_file_explorer`（Finder/Explorer）、原生目录选择、剪贴板、UI 偏好、外部链接、自动更新、GPUI UI |
| `acliv-web` | Axum/鉴权/HTTP 适配、输入校验、错误码映射；不编译 desktop feature |

**适配层保留差异**：核心共享业务逻辑，但传输层行为保持现状——Tauri 空查询返回空结果（`cmd.rs:125`），Web 对空查询做参数校验（`web/src/main.rs:999`）；索引查询错误的 HTTP 映射（`main.rs:1161`）与桌面 `Result<_, String>` 各自保留。不要为“统一”改变现有接口响应。

### 3.4 组件策略（D2 收敛）

| 组件 | 策略 |
| --- | --- |
| 整体布局、侧栏、会话卡片、消息气泡、工具调用组合、进度导轨、搜索结果样式 | **自定义 GPUI 元素**，保持 acliv 视觉 token |
| 文本输入框、IME/组合输入、文本选择与复制、焦点管理 | **优先复用 GPUI Kit / `gpui-base`**，避免重造输入法 |
| 日期选择器、虚拟列表/滚动容器、弹窗基础行为、Markdown 基础渲染 | **优先复用 GPUI Kit**，外观按需定制 |
| 原生目录选择、剪贴板、文件管理器、终端、更新 | 桌面 platform 层封装（M13/M14） |

### 3.5 构建与工具链迁移清单

引入 workspace 会影响 Docker、CI、版本脚本与 benchmark（详见 §10.5）。Wave 1 除核心 crate 抽取外，必须同时改造 `deploy/Dockerfile`、`.github/workflows/*`、`scripts/*` 与 `src-tauri/src/bin/search-benchmark.rs`，并在验收中运行 Web Docker 构建与 CI 检查。

## 4. 模块总览

| 编号 | 模块 | 现有来源 | 依赖 |
| --- | --- | --- | --- |
| M0 | 公共核心层抽取与解耦 | `src-tauri/src/*`、`src-tauri/web` | 无 |
| M1 | GPUI 应用外壳、窗口、主题与持久化 | `App.svelte` 外壳、`app.css`、`tauri.conf.json` | M0 |
| M2 | i18n、格式化与资源 | `src/lib/i18n/*`、`App.svelte` 工具函数、`public/brands` | M1 |
| M3 | Provider 与路径设置 | `cmd.rs` 路径命令、`App.svelte` 设置弹窗 providers 页 | M0, M1, M2 |
| M4 | 会话列表与项目分类 | `App.svelte` 列表区、索引分页/项目命令 | M0, M1, M2 |
| M5 | 会话详情壳与交互 | `App.svelte` 详情区、终端/删除命令 | M0, M2, M4 |
| M6 | Markdown 与代码块渲染 | `Markdown.svelte`、`marked`/`highlight.js`/`DOMPurify` 用法 | M5 |
| M7 | Mermaid 图表 | `Markdown.svelte` Mermaid 部分 | M6 |
| M8 | 全文搜索弹窗 | `App.svelte` search modal、`search_content` | M0, M4, M6 |
| M9 | 索引设置与索引库 | `App.svelte` 设置弹窗、watcher 事件 | M0, M3, M4 |
| M10 | 历史清理向导 | `App.svelte` cleanup 相关逻辑与模板 | M0, M3, M9 |
| M11 | 通用弹窗、确认与反馈 | `App.svelte` dialog/toast 区域 | M1 |
| M12 | 桌面版本与更新 UI | `updater.ts`、`App.svelte` about/update | M1（更新后端由 M14 提供） |
| M13 | 平台集成 | `cmd.rs`、`terminal/`、`App.svelte` 桌面交互 | M0, M1 |
| M14 | 打包、签名与更新机制 | `scripts/`、CI、Tauri bundle/updater 配置 | M0, M13（与 M12 约定状态接口） |
| M15 | CI、检查脚本与开发体验 | `scripts/check.*`、`.github/workflows`、`AGENTS.md` | 全部 |

## 5. 分模块设计

### 5.1 会话详情渲染专项设计（M5–M7）

渲染流水线：

```mermaid
flowchart LR
    A[原始消息] --> B[消息规范化]
    B --> C[消息分组]
    C --> D[逻辑消息块]
    D --> E[虚拟列表]
    E --> F[可见消息解析]
    F --> G[Markdown 渲染]
    F --> H[代码高亮]
    F --> I[Mermaid 渲染]
    G --> J[布局与高度更新]
    H --> J
    I --> J
    J --> K[滚动锚点修正]
```

组件选择：

| 场景 | 优先评估 |
| --- | --- |
| 项目/会话/搜索结果/清理候选项 | GPUI Kit `VirtualList` |
| 可变高度的会话详情消息列表 | GPUI Kit `MessageScroller`（含消息虚拟化、尾部跟随、按消息定位、逻辑滚动位置恢复；v1.1.0 文档）或 GPUI `List` |
| Markdown 消息 | GPUI Kit `TextView` + `MarkdownPlugin` |

缓存策略：

| 缓存 | 失效条件 |
| --- | --- |
| 原始消息 | 会话内容修订、来源切换 |
| 消息分组结果 | 原始消息或分组规则变化 |
| Markdown 解析结果 | 内容变化 |
| 代码高亮 | 内容、语言、主题变化 |
| Mermaid 图片 | 图表源码、主题、渲染参数变化 |
| 布局高度 | 宽度、字体、折叠状态、图片加载完成 |

缓存必须有总内存上限与淘汰策略（LRU/按会话释放），避免浏览大量会话后内存持续增长。

滚动位置采用**逻辑锚点**而非绝对像素：`provider_id`、`session_id`、`message_seq`/`message_id`、`offset_within_message`、`at_bottom`。窗口宽度变化、图片加载、折叠展开后仍能恢复到原阅读位置。注意现状只在同一次运行内用 `sessionStorage` 恢复滚动，跨重启不保留（与 D7 一致）。

搜索高亮采用两级行为：

1. **必须**准确定位并高亮命中消息块（现有功能：`App.svelte:1810` 判断命中块并整块高亮；`SearchFragmentHit` 只有 `seq`/片段，无精确文本区间）。
2. **尽力**做词级高亮：GPUI Kit `TextView` 的 range highlight 使用渲染后文本的 UTF-8 字节偏移；Markdown 标记与 HTML 内容会影响偏移映射，HTML 视图不支持 range highlight。无法可靠映射时保留消息块级高亮，不为词级高亮扩大搜索索引改造范围。

验收重点：超长 Markdown、大量工具调用、thinking 折叠、动态高度代码块、大表格、Mermaid、图片异步加载、搜索跳转、消息追加、滚动恢复组合在一起时，滚动稳定、内存可控、无整页渲染失败。

### 5.2 富内容安全与资源限制（M6/M7）

历史会话内容可能来自 Agent 输出、工具返回值或外部数据，按不可信内容处理：

| 内容 | 处理策略 |
| --- | --- |
| HTTP/HTTPS 链接 | 仅用户点击后交默认浏览器打开 |
| 自定义 URL Scheme | 仅允许明确白名单，避免任意调起系统应用 |
| 本地文件链接 | 明确路径解析与用户确认策略 |
| 远程图片 | 明确是否自动加载、缓存与隐私影响（默认策略在 M6 前置确认） |
| 本地图片 | 限定可访问路径范围 |
| Data URI | 限制体积与允许的 MIME 类型 |
| 内联 SVG | 禁止脚本与未经允许的外部资源 |
| Mermaid | 限制输入复杂度、渲染耗时与输出图片尺寸 |
| 超长代码块 | 限制同步高亮工作量（超阈值降级/按可见部分高亮） |
| 图片/Markdown/Mermaid 缓存 | 设置内存上限与淘汰；单项失败只影响该项，不阻塞其余消息 |

不执行 HTML/脚本；不因单张图片解码失败或单个 Mermaid 渲染失败导致整条会话或整个详情页空白。

### M0 公共核心层（Wave 1）

目标：把桌面与 Web 共用的 Rust 逻辑抽为框架无关库，保持行为与测试不变。

任务：

1. **M0.1 核心 crate 抽取**
   - 新建 `crates/acliv-core`，迁入默认能力：`paths.rs`、`session_manager/`、`search_index/`、共享业务服务。
   - `watcher/`、`terminal/` 放在 core 的 `desktop` feature 后（`features = ["desktop"]`）；`acliv-web` 不启用该 feature，避免编译桌面依赖（§3.3）。
   - 保持现有模块路径与公开函数签名，减少 Tauri/Web 两端改动；`src-tauri/src/bin/search-benchmark.rs` 改为依赖 core（去掉 `#[path]`）。
   - 测试随模块迁入；env 相关测试继续串行执行（参考 AGENTS 测试命令）。
2. **M0.2 watcher 解耦（feature `desktop`）**
   - `start_search_index_watcher` 改为接收回调（如 `Arc<dyn Fn(SearchIndexSyncEvent) + Send + Sync>`）并返回可停止句柄；核心不引用 Tauri。
   - Tauri 适配层继续 `emit("search-index-sync", payload)`；GPUI 适配层将事件送入 UI 更新通道。
   - 保持 800ms 批处理、5s 重发现等现有策略不变，避免改变同步语义。
3. **M0.3 命令编排下沉**
   - 把 `cmd.rs` 中与框架无关的业务编排移入核心 service/API，例如：
     - `delete_session` 的「删除源会话 + 删除索引 + source missing 回退」；
     - `search_content` 的 trim/limit 默认值与查询；
     - `list_indexed_sessions*` 参数归一化；
     - `scan/execute_history_cleanup` 委托。
   - **传输层行为保留**：Tauri 空查询返回空结果（`cmd.rs:125`），Web 空查询参数校验（`web/src/main.rs:999`）与索引错误 HTTP 映射（`main.rs:1161`）继续由各自适配层负责；不强行统一。
   - 共享 `serde` 结构体保留 `camelCase`，供 Web JSON 与 GPUI 直接复用。
   - Tauri command 只做参数接收和 `spawn_blocking` 封装，直到 Wave 7 删除。
4. **M0.4 桌面平台文件操作**
   - `open_in_file_explorer`（macOS Finder / Windows Explorer）从 `cmd.rs` 移到 `acliv-desktop` 的 `platform` 模块（不是 core，Web 不编译）。
   - 目录选择：Tauri 用 dialog 插件，GPUI 用 `rfd` 或平台接口（Wave 0 验证）。
5. **M0.5 配置存储约定（D7 已确认：首版重置为默认值）**
   - 数据目录沿用 `paths.rs` 的 `app_data_dir()`：`dirs::data_local_dir()/acliv`（`ACLIV_HOME` 可覆盖）；搜索索引固定在 `acliv/search-index/search.db`（`ACLIV_INDEX_DIR` 可覆盖），迁移不改变这两个位置。
   - 为并行开发/测试新增可选 `ACLIV_APP_DATA_DIR`：**只覆盖 `app_data_dir()`**（`config.json`、`search.db`、`ui-state.json`），不影响 `home_dir()` / provider 默认路径解析；默认行为不变（§3.2）。
   - provider 路径覆盖已保存在 `acliv/config.json`（`paths.rs` 的 `PathConfig { providerOverrides }`），迁移后继续读写同一文件，**不随 UI 偏好重置**。
   - 新增 `acliv/ui-state.json`（独立文件，避免 `PathConfig` 反序列化时丢弃未知字段），保存原 localStorage 的 UI 偏好并带 `version` 字段；首版不导入旧 WebView 的 localStorage，缺失键用默认值：`theme=dark`、`locale`=系统 locale 检测（仅 `zh*`→中文、`en*`→英文；其它语言或无来源统一回退英文）、`source`=自动选首个可用来源、`paneLayout=comfortable`、`compactProjectPaths=true`、`showSessionIds=true`、`showProcessDetails=false`、`sidebarWidth=288`、`sidebarCollapsed=false`、`resumeTerminal`=自动默认终端。**隐藏工具调用仅为运行态，不持久化**（现状）；**详情滚动位置当前用 `sessionStorage`、重启不保留**，GPUI 改为进程内按会话保存。完整清单见 §10.2。
   - 重置范围仅 UI 偏好；会话索引、provider 路径、会话源文件、删除/清理等业务数据不受影响。
6. **M0.6 数据层保持不变（已确认无需改数据库）**
   - `search.db` 的建表/迁移由 `search_index/schema.rs` 管理（当前 `SEARCH_SCHEMA_VERSION = 3`），所有读写封装在 `search_index` 公开函数内；GPUI 调用同一批函数，不改表结构与查询语义。
   - 启动时与现状一致调用 `migrate_index_on_startup`（Tauri 在 `lib.rs:26`，Web 在 `main.rs:345`）。
   - Provider 原始数据库继续只读访问；`delete_session`、历史清理、索引刷新沿用现有事务与保护逻辑。
   - 桌面配置不落 SQLite（见 M0.5 的 `ui-state.json`）；并发模型不变（每次按需打开 `rusqlite::Connection`，`search_index/db.rs`）；未来新功能另增 schema version。

**前置/待补齐**

- 依赖锁定：`gpui` / `gpui-kit` 固定版本/git rev、Rust 工具链与 MSRV、Cargo 特性；GPUI 类型体系/平台/渲染相关依赖不得出现不兼容重复版本（普通依赖多版本不强制限制）。
- 边界用例清单：等长修改、部分写入、缺失目录、并发刷新、清理部分失败、索引损坏恢复、只读 provider 库等映射到核心测试。
- 数据目录约定：`ACLIV_HOME` / `ACLIV_INDEX_DIR` / 新增 `ACLIV_APP_DATA_DIR`（§3.2）与 `acliv/config.json`、`search.db`、`ui-state.json` 位置；`search-benchmark` 迁移验证。
- 依赖许可清单（交由 M15 统一汇总/NOTICE）。
- Wave 1 同步改造 Docker/CI/版本脚本/benchmark（§10.5），验证 Web Docker 构建。

验收：

- `acliv-core` 不依赖 `tauri`；`acliv-web` 不启用 desktop feature、不编译 watcher/terminal；`cargo tree` 确认。
- 现有 113 个桌面测试与 3 个 Web 测试全部通过（迁移后执行路径按 workspace 调整）。
- Tauri 桌面版与 Web 版在本阶段用户可见行为不变；Web Docker 构建与 CI 检查通过。
- `ACLIV_APP_DATA_DIR` 隔离验证：开发数据目录与默认目录互不写入。

### M1 应用外壳、窗口、主题与持久化

现状：单窗口 1200×800、最小 800×600、标题栏 Overlay/隐藏标题、macOS traffic light 位置（`tauri.conf.json`）；主题 `dark/light` 存 `localStorage`；侧栏宽度 288（220–420）可拖拽；`app.css` 定义设计 token 与滚动条等 740 行样式。

实现要点：

- 视觉验收级别与窗口外观以 §9 的 D1、D2、D11 为准；先按当前样式 token 建立 `theme.rs` 映射再搭界面。
- 样式迁移说明（D1/D2）：GPUI 无 CSS/DOM，Tailwind/`app.css` 不能直接复用，但布局、颜色、间距、圆角、边框、字体、阴影、hover、动画都有等价样式方法，可按 token 逐项翻译。浏览器特有渲染无法逐像素一致：`backdrop-blur`（3 处）、`<dialog>` 顶层/遮罩（3 处）、原生 `<select>`（3 处）、`@keyframes`/过渡动画、`::-webkit-scrollbar` 样式、`details/summary` 标记、sticky 定位、`color-mix`、响应式断点（桌面最小窗口 800×600，多数 `max-sm/max-md` 规则不生效）、字体光栅化与文本排版差异；逐项记入允许差异清单。若要求逐像素一致只能保留 WebView（不属于本次迁移）。
- GPUI 入口初始化、窗口参数、最小尺寸、标题；标题栏与 macOS traffic light 按 Wake 的做法验证（透明标题栏 + 自定义 traffic light 位置，外层包 GPUI Kit/Wake 的 Root 容器），若当前 GPUI 版本能力不足则采用标准标题栏并记录差异（D11）。
- 主题 token 重做：颜色、圆角、边框、选中、hover、muted、强调色、错误色；dark/light 切换与持久化（`config.rs` → `ui-state.json`）。
- 侧栏拖拽调整宽度、折叠、窗口尺寸变化；持久化写入 `ui-state.json`。
- 全局键盘路由：Esc 关闭当前弹窗/停止搜索、搜索上下选择与回车、弹窗焦点陷阱。
- 字体加载（D8）：macOS 先用系统 SF/PingFang；出现缺字再评估内置 Noto Sans CJK，不在首版内置。

**前置/待补齐**

- Wave 0 验证：透明标题栏 + traffic light 复刻、窗口拖拽/缩放/最小尺寸（D11）；macOS/Windows 中文 IME 与系统字体显示。
- 设计 token 清单：从 `src/app.css` 提取全部颜色/字号/圆角/边框/阴影/hover 状态到 `theme.rs` 对照表；列出 L1 允许差异项。
- 字体映射表：`--font-sans` / `--font-mono` → 各平台 GPUI 字体族名、回退顺序、行高/字重。
- 配置 schema：`ui-state.json` 字段类型/默认值/版本号、损坏或非法值回退、原子写入；详情滚动为进程内会话状态；`acliv:locale` 纳入配置。
- 平台菜单与焦点：macOS App/Edit/Window 标准菜单（复制/粘贴/全选等）、Windows 菜单/快捷键、启动焦点、关闭行为、按数据目录的进程单实例锁（已实现，见 §6.8.3）。

验收：启动进入主界面；窗口/主题/侧栏配置重启后保留；键盘可完整操作首屏；中英文显示无缺字。

### M2 i18n、格式化与资源

现状：`src/lib/i18n/en.ts`、`zh.ts` 各 321 行；`App.svelte` 中约 196 个 `t()` key；支持 **`{{name}}` 双花括号插值** 与 `UiMessage` 错误包装；语言偏好键 `acliv:locale`（`src/lib/i18n/index.ts:13`），无存储时按 `navigator.language` 检测；时间用 `Intl.DateTimeFormat` / `Intl.RelativeTimeFormat`；字节格式化 `formatBytes`；provider 名称与图标映射；品牌图片在 `public/brands`。

实现要点：

- 将 en/zh 文案迁移为 Rust 表（编译期常量或资源文件），保留 key 名称与插值规则。
- 时间/相对时间/字节格式化用 `chrono` 等纯 Rust 实现；中文/英文格式需与现状对齐。
- Provider 显示名、图标、主/次 source 排序与现有规则一致。
- 图标与图片资源嵌入或随包分发（品牌图、应用图标、lucide 风格图标）；GPUI Kit 图标体系与现有 SVG 的映射逐项确认。

**前置/待补齐**

- i18n 迁移规范：en/zh 全部 key 清单（含 `acliv:locale`）、错误码到文案映射（`uiMessageFromError`）、`{{name}}` 插值/复数规则、系统语言检测（桌面系统 locale / Web navigator）。
- 资源与图标清单：`App.svelte` 使用的 lucide 图标、`public/brands` provider 图标、`src-tauri/icons`；嵌入/按需加载方式；第三方资源许可/署名。
- 日期、相对时间、字节数格式化对照表（中英文）。

验收：中英文切换即时生效；所有 key 无缺失；日期、相对时间、字节数显示与 Web 端一致或差异有记录。

### M3 Provider 与路径设置

现状：`list_provider_paths`、`set_provider_path`、`reset_provider_path`、`pick_provider_directory`；设置弹窗 providers 页展示路径、可读状态、env/override/default 来源，支持编辑、重置、选择目录、打开目录；桌面显示目录选择按钮，Web 隐藏。

实现要点：

- 桌面 GPUI 直接调用核心路径 API；目录选择用原生对话框。
- 路径编辑状态机、保存中状态、错误提示、重置确认。
- 可读/不存在状态展示；「打开目录」调用 `acliv-desktop::platform` 文件管理器函数（macOS/Windows）。
- 不迁移 Web 端隐藏“选择目录/打开目录”的分支逻辑；GPUI 保留桌面能力（文本编辑、保存、重置、复制在两端都有）。

**前置/待补齐**

- 目录选择方案确认：GPUI 下采用 `rfd` 或平台原生 API（Wave 0 验证可用性）。
- 错误/空态/加载态清单：provider 不可读、env 覆盖、保存/重置失败等文案 key 与 toast 行为。
- Web/桌面 provider 路径行为对照用例（两端都有的文本编辑/重置/复制 + 桌面独有的选择目录/打开目录）。

验收：可修改/重置 provider 路径并立即反映到会话列表；非法路径、不可读目录有明确错误；环境变量覆盖状态显示正确。

### M4 会话列表与项目分类

现状：会话来自 `list_sessions`（扫描源）与索引列表（`list_indexed_sessions_page`、`list_indexed_projects`）、`list_indexed_sessions_by_source_paths`；按 source 与项目分组；默认按最近活跃排序；支持 fork/分支/子代理显示、会话标题、摘要、归档标记、会话 ID 显示开关、紧凑路径、首条会话 hover 预览。**注意分页口径**：主会话列表一次加载上限 5000 条（`App.svelte:1297`），50 条/页只用于设置中的索引库列表（`App.svelte:1356`）。

实现要点：

- 列表状态 Entity：source 选择、项目列表、主会话列表（上限 5000）、加载态、错误态、刷新。
- **会话定位与已加载列表解耦**：`selectConversation()` 现状先从 `allSessions` 查找；GPUI 必须支持“搜索结果/索引库/深链指向当前列表之外的会话”直接进入详情（按 provider+session 加载详情，不依赖主列表已包含该项）。
- 用 GPUI Kit `VirtualList` 承载项目/会话列表，避免长列表全量布局。
- 请求竞态处理：Svelte 的 `searchRequestToken` 思路改为可取消/可丢弃结果的 task 模型；组件卸载或切换 source 时丢弃过期结果。
- 保持与索引一致性：索引未就绪时的回退扫描、同步中状态、空状态文案。
- 保留排序与筛选行为；hover 预览、索引库 50 条分页边界和滚动位置恢复。

**前置/待补齐**

- 状态与异步模型：会话/索引 Entity 职责、请求取消/竞态丢弃、缓存、主列表 5000 上限与索引库每页 50 边界、刷新策略、索引导入进度、错误回传（§3.1）。
- 性能基线（Wave 0 测量）：冷启动、内存、列表滚动、切换 source/项目。
- 错误/空态/加载态清单：空库、索引未就绪/损坏、目录缺失、同步中。

验收：10k 会话量级（或当前最大本地库）滚动流畅；切换 source/项目/分页无陈旧结果；空库、索引损坏、目录缺失均有可理解提示；列表外会话可直接打开详情。

### M5 会话详情壳与交互

现状：详情加载优先 `get_indexed_session_messages`，失败回退 `get_session_messages`；`messageLoadPromises` 合并重复请求；支持消息块分组（`toolCalls.ts` 99 行）、工具调用折叠、仅看最终回答（隐藏函数调用，运行态）、显示过程详情（持久化）、时间戳显隐、进度锚点与悬停预览、搜索命中定位与滚动、复制恢复命令、恢复终端下拉与 launch、打开项目目录、删除会话确认、返回列表。**详情滚动位置当前存 `sessionStorage`（`App.svelte:743`），仅本次运行内恢复，应用重启不保留。**

实现要点：

- 详情状态 Entity：loading/empty/error/sourceMissing；消息缓存与去重；切换会话取消旧任务。
- 将 `toolCalls.ts` 分组逻辑移植到 Rust，并补单元测试覆盖嵌套工具调用、错误标记、截断。
- 头部交互：会话标题、工作区菜单、恢复命令复制、终端选择与启动（复用核心 terminal API）、删除确认、返回。
- 虚拟化消息容器优先评估 GPUI Kit `MessageScroller`（消息虚拟化、尾部跟随、按消息定位、逻辑滚动恢复），或 GPUI `List`；滚动状态采用 §5.1 的逻辑锚点，进程内按会话保存（不落盘）。
- 搜索跳转：通过消息 ID/seq 定位，目标是尚未渲染的消息时先滚动加载到目标再高亮（块级必做，词级尽力）。
- 消息渲染交由 M6/M7；M5 负责布局、折叠与状态。

**前置/待补齐**

- 性能基线（Wave 0 测量）：打开最大本地会话耗时、万级消息滚动帧时间与内存、虚拟化锚点/搜索跳转定位；验证 `MessageScroller` 或自建列表。
- `toolCalls.ts` 行为对照表（消息块分组、嵌套工具调用、错误标记、截断）与对应单测。
- 错误/空态/加载态：source missing、无消息、加载失败回退、删除确认/失败。
- 逻辑滚动锚点字段与进程内存储约定（§5.1）；`MessageScroller`/`TextView` 实际 API 验证。

验收：大消息会话打开时间与内存达到 Wave 0 基线目标；重复快速切换会话无错位；终端启动、复制命令、删除、打开目录在 macOS/Windows 可用（macOS 为发布验收，Windows 为开发构建功能验证；Linux 仅 Web）。

### M6 Markdown 与代码块渲染

现状：`Markdown.svelte` 383 行：输入规范化（CRLF、零宽字符、行首数字引用清理）、`marked` GFM + breaks、`highlight.js/lib/common` + powershell/dos、代码语言 `html`/`css` 屏蔽、表格包装、代码复制按钮、链接新窗口打开、DOMPurify 清洗、Mermaid 占位。

实现要点：

- 视觉还原标准按 §9 的 D1（已确认 L1 高保真）执行，差异需列入验收清单；HTML 与 Mermaid 降级策略见 D9。
- 参考实现：Zed `crates/markdown`（`pulldown-cmark` 解析、自定义事件与样式、`html5ever` + `html_rendering.rs` 渲染 HTML 子集）以及 Wake 的 GPUI 消息渲染/主题做法（Wake 依赖 `gpui` + `gpui-component`，虚拟列表 + 消息视图）；优先评估 GPUI Kit `TextView::markdown` + `MarkdownPlugin`，缺失行为对照 Zed 实现补齐。
- 代码高亮：开启 GPUI Kit/syntect（或按需 tree-sitter）；先比对现有 `highlight.js/lib/common` + powershell/dos 覆盖语言，补齐或配置等价语法集。
- 移植输入规范化与代码语言白名单/屏蔽规则；代码块复制按钮、语言标签、表格样式与滚动。
- 外链通过 `cx.open_url` 打开默认浏览器；不执行 HTML/脚本；URL scheme、本地链接、远程/本地图片、Data URI、SVG 与资源限制按 §5.2 执行。
- 内联 HTML（D9 已确认）：尽力渲染、能做多少做多少；参考 Wake 的消息/代码块渲染组织与 Zed 的 HTML block 解析/渲染子集（`html5ever` → 段落、列表、表格、图片等结构标签），不做通用 CSS/JS；不支持部分降级为纯文本或剥离，记录差异清单，不引入 WebView。
- 搜索命中高亮两级：**消息块级高亮必做**（对齐现状 `App.svelte:1810`）；词级使用 `TextView` range highlight（UTF-8 字节偏移，HTML 内容/标记会偏移）尽力而为，无法可靠映射时保留块级，见 §5.1/M8。

**前置/待补齐**

- Wave 0 夹具：Markdown fixture（标题、列表、嵌套引用、表格、代码块、行内代码、链接、图片、删除线、任务列表、HTML 片段、长段落、中英混排、超长单行）与现有渲染截图基线。
- Markdown 图片处理：梳理消息/内联 HTML `<img>`（远程 URL、本地路径、data URI）加载需求；GPUI 侧加载、缓存、失败占位与安全策略。
- HTML 子集保留/降级策略与差异清单（参考 Wake/Zed 实现）。
- `highlight.js/lib/common` + powershell/dos 语言覆盖对照与高亮映射。
- 搜索命中高亮范围/跳转定位约定（块级必做、词级尽力；配合 M5/M8 与 §5.1）。
- 富内容安全与资源限制策略（§5.2）：链接 scheme、图片加载与缓存、SVG/Data URI、超长代码块阈值。

验收：建立 Markdown fixture 集（标题、列表、嵌套引用、表格、代码块、行内代码、链接、删除线、任务列表、HTML 片段、长段落、中英混排、超长单行），与现有渲染截图逐项对照，差异有清单并确认可接受。

### M7 Mermaid 图表

现状：`mermaid` 动态加载，支持任意 Mermaid 语法；渲染失败显示源码 fallback；点击 SVG 打开放大层，支持缩放（0.5–1 附近范围）与拖拽平移、Esc 关闭；主题 neutral。

实现要点：

- 支持范围与解析/渲染行为**以 Zed 为准**（已确认并验证）：`mermaid-rs-renderer` 解析布局并输出 SVG → 光栅化为 GPUI 图片 → 按图缓存（只重渲染变化的图），支持图表缩放（Zed 上限 2.0）与点击放大；不要求覆盖 mermaid.js 全部图类型或逐像素一致。GPUI Kit 的 `gpui-kit-markdown-extras` 同源，优先评估复用；Wake 的 GPUI 渲染组织可作 UI 参考。
- 未支持图类型按 Zed 行为 fallback 显示源码 + 错误提示（保留现有 fallback 体验）。
- 放大查看：点击图表进入 overlay，支持缩放/平移/Esc 关闭（参考 Zed 的缩放/缓存实现，用 GPUI image/SVG 能力实现）。
- 图表渲染放后台任务，避免阻塞 UI 帧；同一消息多次渲染需缓存结果。
- 复杂度/渲染耗时/输出尺寸限制、失败隔离与缓存上限按 §5.2 执行。

**前置/待补齐**

- Wave 0 统计本地历史 Mermaid 图类型分布，对照 Zed 覆盖清单输出“支持/fallback”清单。
- 放大/缩放交互验收标准（缩放范围、平移、Esc、缓存）与 Zed 实现对照。
- 后台渲染/缓存策略与失败错误提示文案。

验收：抽样会话中支持的图类型渲染正确率与失败可回退；放大层交互可用；无 JS 依赖，不因 Mermaid 解析失败阻塞其余消息展示。

### M8 全文搜索弹窗

现状：搜索弹窗包含输入框、防抖 180ms 查询、空查询显示最近 4 条会话（当前 source/时间范围内按最近活跃）、结果列表（标题、会话 ID、片段、摘要，标题/会话 ID/摘要/项目等命中用元数据过滤）、当前 provider 范围与“全部项目/当前项目”切换、时间范围（all/7d/30d/90d）、排序（相关度/最近）、默认 50 条结果、`searchRequestToken` 防旧结果覆盖、键盘上下循环选择/回车/Esc、输入法组合期间不提交、命中跳转详情并高亮（当前按命中消息块整块高亮，`App.svelte:1810`）、结果计数、加载态与空态；搜索异常时回退元数据搜索结果（`buildMetadataSearchResults`）。

实现要点：

- 搜索 Entity：query、filters、results、selection index、pending、request token/取消；180ms 防抖；IME 组合期间不触发。
- 调用核心 `search_content`；**保留适配层校验差异**（桌面空白 query 返回空结果、Web 参数校验）。空查询展示最近 4 条，不调用全文搜索。
- 搜索异常（索引未就绪/失败）回退 `buildMetadataSearchResults` 等价逻辑（标题/会话 ID/摘要/项目路径匹配，受 source/时间/项目过滤与排序约束，上限 50）。
- 结果列表虚拟化；选中项滚动可见；上下键循环选择；点击/回车进入会话并按命中消息定位（目标会话不在当前已加载列表也可打开，M4）。
- 命中高亮：M5/M6 定位到 `seq` 对应消息块；块级高亮必做；词级按 §5.1 两级策略尽力，不扩大索引。
- 弹窗内快捷键与焦点管理复用 M11。

**前置/待补齐**

- 状态与异步模型：180ms 防抖、请求取消/竞态丢弃、默认 50 上限、selection index 与循环选择、IME guard。
- 搜索命中高亮与跨消息定位约定（块级必做、词级尽力；与 M5/M6 协同）。
- 大结果集滚动性能基线与行为对照用例：空查询最近 4、当前 source 范围、全部/当前项目、元数据回退、搜索失败态、时间范围与排序。

验收：大结果集（50 条）滚动流畅；连续输入无旧结果覆盖新结果；命中跳转落点准确；空查询最近 4 条、180ms 防抖、当前来源搜索、项目切换、元数据回退、上下循环选择、IME 组合守卫与现有行为一致。

### M9 索引设置与索引库

现状：设置弹窗 6 个页签：`general`、`overview`、`cleanup`、`sessions`、`providers`、`about`（`App.svelte:108-114`）。包含：

- general：语言、界面密度/面板布局、紧凑路径、显示会话 ID（以上持久化）；**隐藏工具调用仅为运行态（`App.svelte:505`，不写入配置，重启恢复隐藏/默认状态）**；
- overview：数据库路径、项目/会话/消息计数、数据库大小、同步状态、来源统计（主来源 + 折叠其他来源）、同步/重建按钮、进入清理；
- sessions：索引库分页列表（每页 50）、provider/project 下拉过滤、点击打开会话、分页控件；
- providers：见 M3；
- about：版本信息与更新（M12）。

实现要点：

- 设置弹窗外壳（页签导航、标题/副标题、关闭、遮罩）归入 M11/M9 共用壳。
- 状态 Entity：索引状态轮询/刷新、同步/重建任务运行态与结果提示、watcher 同步事件订阅（phase/count/total/status/changedSources）。
- 索引库分页与筛选：`list_indexed_sessions_page`、`list_indexed_projects`；过滤条件变更重置到第 1 页；页码边界处理。
- 同步/重建运行中禁用按钮、显示进度或状态；失败展示错误。
- `general` 持久化设置项绑定 `ui-state.json`（`config.rs`），修改即时生效；隐藏工具调用仅更新运行态、不落盘。

**前置/待补齐**

- 状态与异步模型：同步/重建运行态、watcher 事件（phase/count/total/status/changedSources）到 UI 状态映射、错误回传。
- 索引状态字段/统计口径与 Web 端一致性对照。
- 错误/空态/加载态清单与性能门槛（索引状态刷新、sessions 页翻页/过滤）。

验收：索引状态数据与 Web 端一致；同步/重建/监听更新后 UI 状态及时刷新；sessions 页翻页/过滤/空态正确；持久化设置项重启后保留，隐藏工具调用保持运行态行为。

### M10 历史清理向导

现状：设置弹窗 cleanup 页，包含：

- 筛选：预设时间（1y 等）、自定义起止日期、provider 多选、项目多选、`只清理 ACLIV`/`同时删除核验过的本地会话文件`；
- 日期选择弹层：月历、星期、上/下月切换、键盘导航、选中/清除；
- 扫描：加载项目选项、扫描候选、失败 provider 提示、错误提示；
- 结果：按 `both` / `index_only` / `local_only` / `unconfirmed` 分组、候选选中/全选/清除、展开详情（文件列表、依赖、跳过原因）、归档标记、文件删除支持状态；
- 确认与执行：二次确认弹窗、执行中状态、结果汇总（DB 删除、文件删除、失败项与错误）、返回筛选；
- 滚动时 sticky 操作条与底部操作区。

实现要点：

- 拆为独立向导 Entity/视图：`Filters`、`Scan`、`Results`、`Confirm`、`Result` 状态机；保持请求结构 `HistoryCleanupScanRequest` / `HistoryCleanupExecuteRequest` 不变。
- 日期选择器优先用 GPUI Kit `Calendar`，自定义双字段、键盘导航、清除与范围合法性校验；若样式/交互不匹配则自绘。
- 结果列表虚拟化；分组折叠、全选/反选逻辑补齐单元测试。
- 执行入口需二次确认，明确文件删除不可逆提示；执行中禁止重复触发。

**前置/待补齐**

- 错误/空态/加载态清单：无候选、扫描失败、部分执行失败、文件删除保护、确认取消。
- 大候选集性能/虚拟化策略与日期选择器键盘交互规范。
- 清理边界用例（等长修改、部分写入、missing roots 等，配合 M0 测试映射）。

验收：与现有扫描/执行结果字段完全对齐；大结果集滚动可用；选择状态、展开状态、确认流程无错误；失败项可读且保留现有保护规则（核验后才删除文件）。

### M11 通用弹窗、确认与反馈

现状：`<dialog>` 搜索、设置、清理确认、删除确认、Mermaid 放大；toast（同步中/成功/失败）；遮罩点击关闭、Esc 关闭、焦点行为；响应式与动画（`animate-modal` 等）。

实现要点：

- 统一 modal/sheet 机制：栈式弹窗、遮罩、焦点陷阱、Esc/点击遮罩关闭策略（区分不可关闭的确认框）。
- Toast/通知：同步中、成功、失败，自动消失与手动关闭。
- 删除会话确认框、清理执行确认框复用。
- 键盘与可访问性：保留键盘路径、焦点进入/归还与 Esc/回车行为；AccessKit role/label/action 的全量补齐与读屏验证按 D10 安排在最后阶段（Wave 7 收尾）统一完成。

**前置/待补齐**

- 错误/空态/加载态与 toast 规范汇总（跨模块文案 key、超时/自动消失/手动关闭）。
- 焦点/键盘行为对照表（Esc、点击遮罩、弹窗叠加、确认框不可关闭）。
- 可访问性基线（Wave 0）：用现有 Tauri WebView 桌面版记录 VoiceOver/Narrator 可读的关键控件清单，作为 Wave 7 收尾对照；本模块先保留键盘路径与必要 role/label。

验收：Esc/遮罩/焦点行为符合现有逻辑；弹窗叠加（设置 → 清理确认）正常；主要控件可读可键盘操作（读屏抽验在 Wave 7 最后阶段按 D10 完成，平台为 macOS/Windows）。

### M12 桌面版本与更新 UI

现状：`src/lib/updater.ts` 用 `@tauri-apps/plugin-updater` 与 `@tauri-apps/api/app` 检查更新、下载进度、安装后 relaunch；关于页展示版本、平台、更新渠道、更新状态；Web 模式通过 `/api/app/update-check` 检查 Docker 镜像（保留在 Svelte）。

实现要点：

- 版本信息直接来自编译期常量与平台常量。
- 更新状态机沿用 `idle / checking / available / current / updating / restarting / error` 语义（**`current` 表示已是最新版**）；具体下载/校验/安装由 M14 更新机制提供。
- 若更新检查失败，应用保持可用并给出可重试提示。

**前置/待补齐**

- 与 M14 约定更新后端接口（check/download/install/relaunch 状态、`current`/已最新状态、错误码、版本比较）。
- 更新 UI 状态机平台差异：macOS 发布验收；Windows 仅开发构建验证状态机与离线/失败提示。
- 更新提示/渠道/错误文案对照与离线/重试行为。

验收：版本与平台显示正确；macOS 按 M14 方案验收更新检查/下载/重启；Windows 开发构建验证更新 UI 状态机与离线/失败提示不崩溃。

### M13 平台集成

现状：目录选择（Tauri dialog）、终端恢复（`terminal/`）、打开文件管理器（`cmd.rs` 内 macOS/Windows 实现）、复制（WebView clipboard）、外链打开、拖拽区域（`App.svelte:3642`）、标题栏 Overlay。

实现要点：

- 目录选择：GPUI 桌面使用原生对话框库或平台 API；取消返回 `None`。
- 终端与文件管理器：终端调用 core 的 `desktop` feature；文件管理器调用 `acliv-desktop::platform`（Finder/Explorer）；终端偏好写入配置。
- 剪贴板：GPUI 内置剪贴板 API；需要复制反馈 toast。
- 外链：系统默认浏览器打开；Mermaid/消息内链接均走此路径。
- macOS/Windows/Linux 平台差异：Linux 不做原生桌面（D3），仅 Web；沿用核心现有限制。
- 可访问性对齐现状（D10，**最后阶段实施与验证**）：在 Wave 7 收尾阶段为全部主要交互控件（按钮、输入框、列表/会话项、菜单、弹窗、开关、日期选择器）补齐 AccessKit role/name/state/action，检查 Tab 顺序、焦点归还、Esc/回车行为，并在 macOS VoiceOver 与 Windows 讲述人上做关键路径抽验、与现有 Tauri WebView 桌面版对照；不通过不进稳定版。

**前置/待补齐**

- Wave 0 验证：原生目录选择、剪贴板、外链打开、文件管理器、终端启动、中文输入法（macOS 拼音 / Windows 微软拼音）、透明标题栏与窗口拖拽/缩放。
- 平台菜单与焦点（macOS App/Edit/Window 标准菜单、Windows 菜单/快捷键、启动焦点、关闭行为、按数据目录的进程单实例锁已实现，见 §6.8.3）。
- TCC/权限提示（macOS 访问用户目录数据）与核心平台函数接口。
- 可访问性收尾清单（D10）：AccessKit role/name/state/action 标注范围、VoiceOver/Narrator 抽验路径与对照基线（Wave 7 执行）。

验收：macOS（发布）与 Windows x64（开发构建）验证目录选择、复制粘贴、终端启动、Finder/Explorer 打开、外链打开、窗口拖拽与缩放、中文输入法；可访问性在 Wave 7 收尾验收。

### M14 打包、签名与更新机制

现状：

- macOS：`scripts/build-release-macos.sh` 产出 `.app` + `.dmg` + updater 产物；Tauri 迁移前需要签名与公证环境；当前 GPUI 更新真实性以 minisign 校验为准，Developer ID 签名/公证不作为前提（§6.4、§6.8）。
- Windows：`scripts/build-release.ps1` 产出 MSI/NSIS 与 updater 签名（NSIS 依赖 makensis）。
- 更新：Tauri updater 插件 + GitHub Releases `latest.json`；应用内下载、安装、relaunch。
- Web：Docker 镜像更新检查，留在 Svelte。

实现要点：

1. 打包格式（已确认范围）：
   - macOS（唯一桌面发布产物）：**Apple Silicon arm64** 的 `.app` 放入 `.dmg`；当前分发接受未 Developer ID 签名/公证（§6.4、§6.8，如后续取得证书再启用）；无 Intel x64 构建机/产物；最低系统版本按 §1.1.4 为 macOS 15 Sequoia；
   - **Windows x64：本轮只实现功能并通过开发构建/测试验证，不构建安装包、不发布**；不维护 MSI/NSIS 产物与 Windows 更新链路（后续如需发布再单列方案）；
   - Linux 桌面：仅 Web（Docker），不做原生桌面。
2. **GPUI 更新机制（仅 macOS；D6 已确认直接应用内更新，Wave 0 确定技术实现）**：
   - 优先评估 **Sparkle 2**（macOS 原生更新框架，需处理 Rust/ObjC 集成与发布配置）；备选自研完整 `.app` 更新器（签名校验、替换、权限、失败恢复均需维护）；`self_update` 主要面向单文件可执行，不作为完整 `.app` 更新方案；浏览器下载 DMG 仅作安装兜底，不满足“直接应用内更新”要求。
   - GPUI Kit 文档明确：macOS 必须替换并验证完整 `.app`，仅替换内部可执行文件会破坏签名。
   - **更新失败保留/恢复上一可用的 GPUI 版本**（与“不回退到 Tauri”是两个概念）；安装前校验签名/版本，替换后启动确认，失败可恢复旧包；更新源独立；beta/独立更新渠道不做，仅 release 单渠道（用户确认，见 §6.8.1）。
   - **旧 Tauri 更新源冻结**：`.github/workflows/release.yml` 生成的 `latest.json` 保持指向最后一个 Tauri 版本，不再发布 GPUI 产物，避免 macOS<15 / Intel / Windows 旧用户收到无法启动的更新；旧 Tauri 应用不再被推送新版。
3. **旧 Tauri 用户关系（D6/D7 已确认：不兼容、直接卸载重装）**：
   - 新 GPUI 版不检测旧安装、不自动卸载旧版、不提供 Tauri 升级通道；用户直接卸载旧 Tauri 应用后安装 GPUI DMG。
   - 不导入旧 localStorage/WebView 缓存、不做历史兼容、不提供回滚到 Tauri 的路径；D7 首版 UI 偏好重置默认值。
   - 旧 Tauri 的 WebView 数据由用户卸载旧应用或系统清理，本应用不读取；与框架无关的 `acliv/config.json`（provider 路径覆盖）、`acliv/search-index/search.db` 沿用（同一数据目录）；`ui-state.json` 为 GPUI 新文件，首版未找到即用默认值。
   - Windows 本轮不构建包，不涉及旧版替换。
4. 配置与数据目录：应用数据目录沿用 `dirs::data_local_dir()/acliv`，UI 偏好落 `ui-state.json`，索引数据库位置保持不变（与安装形态解耦）；安装包标识沿用 `com.aicli.historyviewer`（已确认），应用/可执行名沿用 `acliv`。
5. 发布脚本与 CI：拆分桌面发布（GPUI）与 Web 构建；更新 `scripts/sync-version.*`、release notes 检查与发布流程；`latest.json` 冻结用于旧 Tauri 最后版本，GPUI 使用独立更新源。

**前置/待补齐**

- Wave 0：产出可安装的 macOS arm64 `.app`+DMG，验证打包工具链；验证 Sparkle 2 与 Rust/GPUI 的集成可行性（或确定自研方案），并验证“更新失败恢复上一 GPUI 版本”的设计。Developer ID 签名/公证当前不作前提，`ACLIV_EXPECTED_TEAM_ID` 校验路径保持可选。
- 应用标识（已确认沿用）：bundle identifier `com.aicli.historyviewer`、应用/可执行文件名 `acliv`、产品名与版本来源沿用现状；除迁移必需外不做非功能性改动。
- macOS 发布细节：Info.plist（`LSMinimumSystemVersion` 15.0）、arm64 runner、entitlements、TCC 权限提示；Developer ID 签名/公证/staple 仅在取得证书并决定启用时处理（当前不阻塞，见 §6.8）。
- 更新机制细节：方案对比结论（Sparkle 2 / 自研）、更新源与元数据格式、签名验证算法与密钥、下载/校验/原子替换/失败恢复、完整 `.app` 替换、失败回滚上一 GPUI 版本（不做 beta/独立更新渠道，见 §6.8.1）。
- 旧 Tauri 更新源冻结方案：确认 `latest.json` 保持最后 Tauri 版本；macOS<15、Intel、Windows 旧用户仅能继续使用最后 Tauri 版本（不再收到更新）；发布说明说明卸载重装步骤。
- 旧 WebView 数据清理说明：文档给出旧 Tauri WebView 数据目录清单供用户清理；应用本身不读取/不依赖。
- Windows 本轮不构建安装包、不实现 Windows 更新链路；只验证开发构建与功能。
- 发布脚本/CI/文档与迁移说明（含卸载旧版、安装新版步骤）。

验收：在干净 macOS（Apple Silicon）机器上安装、启动、升级到下一版本、卸载；更新失败时可恢复上一 GPUI 版本；旧 Tauri 用户按发布说明卸载旧版后安装新版，新版不读取旧 WebView 数据/不做历史兼容，核心数据（索引/`config.json`）可用；旧 Tauri 更新源不再推送 GPUI 产物。Windows x64 仅做开发构建与功能走查（不产出安装包）。

### M15 CI、检查脚本与开发体验

- 根 `Cargo.toml` workspace；`scripts/check.sh` / `check.ps1` 增加 GPUI 桌面检查与测试，保留 Web 检查。
- `npx svelte-check` 与 `npm run build` 继续作为 Web 前端检查；删除 Tauri 桌面构建脚本前先确认无引用。
- 添加 GPUI 构建矩阵（macOS Apple Silicon 完整检查/测试/打包；Windows x64 做功能编译与测试、不打包），缓存策略参考 `scripts/rust-cache-key.mjs`。
- 参考 Wake 的编译体验配置 GPUI 依赖的开发 profile（如 workspace `opt-level = 1`、依赖 `opt-level = 2`），避免开发构建 UI 卡顿。
- 更新 `AGENTS.md`：目录结构、开发命令、框架无关核心约束、Web 与桌面边界。
- 按 §10.5 改造 `deploy/Dockerfile`、`.github/workflows/*`、`scripts/*`（check/sync-version/assert-version）与 benchmark；CI 路径过滤与缓存适配 workspace。
- 前置/待补齐：依赖版本锁定后的 CI 构建矩阵（macOS arm64 完整检查/测试/打包；Windows x64 功能编译/测试不打包）；发布脚本/CI/文档（配合 M14）；许可合规清单与 NOTICE；将 §7.2 细化为可勾选验收清单（视觉基线/允许差异、性能门槛、可访问性收尾、升级卸载）；README/AGENTS/部署与迁移文档。

## 6. 分批迁移计划

每个 Wave 单独合并；Wave 1 起 `src-tauri` Tauri 桌面版保持可构建发布，GPUI 桌面端以测试构建存在。

| Wave | 内容 | 退出条件 |
| --- | --- | --- |
| 0. 准备与 Spike | 建立基线指标与验收夹具；**纵向原型（真实会话阅读器，§6.1）** + 单项验证：Mermaid 方案、CJK 字体/输入法、复杂消息渲染、性能基线、GPUI Kit 版本与 macOS 打包可行性、**GPUI 更新机制（Sparkle 2/自研）与失败恢复**、macOS 最低版本实测 | 纵向原型退出条件（§6.1）通过；给出 M6/M7/M13/M14 的 go/no-go 记录；基线数据落档 |
| 1. 公共核心与构建适配 | M0 全部；workspace 与核心 crate（desktop feature）；Web crate/benchmark 改为依赖核心；**同步改造 Dockerfile/CI/版本脚本**（§10.5） | 核心 crate 无 Tauri 依赖、Web 不编译 desktop feature；核心/Web 测试全绿；Web Docker 构建与 CI 通过；Tauri 与 Web 行为不变 |
| 2. GPUI 骨架 | M1、M2、M3、M4；**M11 基础弹窗/焦点、M13 平台接口（§6 说明提前项）**；GPUI 可启动、浏览列表与详情（纯文本占位）、路径设置 | macOS 上可日常浏览会话，Windows 开发构建功能走查通过；主题/侧栏/语言持久化生效；基础弹窗/焦点可用 |
| 3. 详情完整 | M5、M6、M7；消息分组、Markdown/代码/Mermaid、工具调用；**M13 终端/复制/文件管理器** | Markdown fixture 对照通过；Mermaid 支持清单内正确、失败可回退；终端与删除流程可用；万级消息滚动/缓存达标 |
| 4. 搜索 | M8；命中定位与跨会话导航 | 搜索过滤/排序/键盘/跳转命中、空查询/元数据回退与 Web 端行为一致 |
| 5. 索引与设置 | M9；watcher 事件接入、缓存一致性 | 索引状态、同步/重建、索引库分页与监听刷新完整可用 |
| 6. 清理与通用弹窗 | M10；M11 复杂确认弹窗 | 清理扫描/选择/确认/执行与失败展示对齐；异常恢复与不可关闭确认框完成 |
| 7. 发布切换与收尾 | M12、M14、M15 收尾；**可访问性收尾（D10，最后实施）**；GPUI macOS 稳定发布（Windows 仅功能开发构建不打包）；清理 Tauri 桌面与 Svelte 桌面分支/依赖；文档更新 | macOS 安装/升级/更新失败恢复/卸载验收通过；发布说明给出旧 Tauri 卸载重装步骤且不兼容旧版；Windows 功能走查通过；可访问性抽验通过；Web Docker 回归通过；删除 Tauri 桌面残留 |

说明：

- Wave 2–6 期间 Tauri 稳定版保持可发布，GPUI 为内部/测试包；并行期间数据隔离按 §3.2（GPUI 开发/测试使用独立数据目录，不写正式索引）。
- **组件按依赖拆开提前实施**：M11 的基础弹窗/焦点在 Wave 2 需要，M13 的终端/复制/文件管理器在 Wave 3 需要，M15 的 Docker/CI/脚本适配在 Wave 1 需要；各模块后续阶段继续补复杂能力与收尾。
- Mermaid 按 D9 与 Zed 保持一致；Wave 0 统计本地图类型分布并明确 fallback 清单，不因个别图类型阻塞整体迁移。
- Web 端只做必要清理（Wave 7 移除 `tauriAdapter`、Tauri 依赖与桌面分支），功能逻辑保持不变；Wave 1 只改构建路径，不改行为。
- 读屏可访问性按已确认安排放到最后阶段（Wave 7 收尾）：功能开发期间保留键盘操作与必要语义，不做全量读屏适配；收尾时统一补齐并在发布前验证。

### 6.1 Wave 0 纵向原型（建议并已确认）

不满足于单项验证：Wave 0 必须用**真实会话数据**做出可运行的 GPUI 会话阅读器原型，覆盖完整技术链路，作为全面推进 UI 重写的门禁。

原型范围：左侧会话列表、右侧消息详情、真实 Rust 核心读取、超长消息虚拟化、Markdown、代码高亮、Mermaid、文本选择与复制、中文搜索输入、搜索命中跳转、主题切换、窗口缩放、新消息追加与滚动跟随。不含完整设置、历史清理、发布界面。

| 验证项 | 通过条件 |
| --- | --- |
| 真实数据 | 能打开当前主要 provider 的真实会话 |
| 大型消息 | 万级消息可正常滚动（帧率/内存达到 §7.3 基线） |
| Markdown | 常见格式完整，异常格式不导致整页失败 |
| Mermaid | 已支持类型正常渲染，其余可降级 |
| 文本选择 | 正常选择、复制，跨消息选择验证通过 |
| 动态高度 | 图片加载、折叠展开后滚动位置稳定 |
| 搜索跳转 | 能定位到尚未渲染的消息 |
| 中文 IME | 拼音输入、候选窗、回车、Esc 正常 |
| 内存 | 连续切换会话后内存可控（缓存上限生效） |
| macOS 打包 | 可打包、安装、启动（当前不要求 Developer ID 签名/公证；更新失败恢复按 §6.8） |
| Windows | 开发构建可运行并完成核心交互 |

**只有纵向原型通过后，才全面推进 Wave 2 之后的 UI 重写。**

### 6.2 Wave 0 原型实施记录（进行中）

已落地 `crates/acliv-desktop/`（GPUI Kit 1.1.0 / `gpui-pre` 0.3.0 快照、`mermaid-rs-renderer` 0.3.1）：

| 项目 | 状态 |
| --- | --- |
| 真实会话浏览 | **已验证**：`scan_sessions()` 列出本地会话（显示前 500 条），首个有 `source_path` 的会话自动通过 `load_messages()` 加载（本机 800+ 消息） |
| 虚拟化消息列表 | **已验证**：`MessageScroller` + `TextView` 渲染；`ACLIV_PROTO_BULK=5000` 追加 5000 条模拟消息（共 5899 条）尾部渲染正常；debug RSS ≈ 224 MB（非 Release，基线未冻结） |
| Markdown/代码/表格 | **已验证**：标题、列表、表格、代码块（含语言标签）、段落与中英混排正常渲染；`TextView` 可选文本 |
| Mermaid | **已验证**：自定义 Markdown block parser/renderer 识别 ```mermaid，`mermaid_rs_renderer::render` → SVG → `ImageFormat::Svg` 图片缓存（上限 64 KiB/128 条）；flowchart 正常显示，包含失败/超限 fallback 结构（fallback 分支待构造用例实测） |
| 搜索与跳转 | **已验证**：输入框（GPUI Input，支持中文粘贴与按钮触发后台搜索）；`Mermaid` 命中 188 处、`迁移` 命中 124 处；命中跳转到未渲染消息并做块级高亮；回车触发（`InputEvent::PressEnter`）已实现，自动化回车未确认、待手工验证 |
| 追加与跟随 | **已验证**：`ACLIV_PROTO_DEMO=1` 或按钮追加含 Markdown/表格/Mermaid 的消息，`MessageScroller::append` 后跟随尾部 |
| 主题 | 已实现 `Theme::change(Dark/Light)` 与按钮；`theme.rs` 已映射 `src/app.css` 主要颜色 token（深/浅两套）；视觉切换待手工点击截图确认 |
| 应用框架与面板 | **已验证**：侧栏项目列表 + Provider 菜单（来源过滤、设置/主题入口）、会话列表/详情视图切换、右下角搜索浮钮、搜索 Modal（Cmd/Ctrl+K）、设置 Modal（Cmd/Ctrl+,，6 个页签：通用/索引概览/历史清理/会话库/Provider 路径/关于）；GPUI 无 CSS，改用 `theme.rs` 颜色元组与 GPUI 样式链 |
| 会话列表/详情增强 | **已编译实现**：会话列表改为 `uniform_list` 虚拟化；详情新增滚动位置恢复（进程内）、右侧进度点导航、隐藏工具调用按钮（仅看回复）、工具体卡片化、代码块右上角复制按钮；筛选与来源/项目选择持久化到 `ui-state.json` |
| 设置/交互增强 | **已编译实现**：通用开关 + 主题 + 侧栏拖拽（`ResizablePanelGroup`，220–480px，写回 `ui-state.json`）；清理自定义日期新增日历弹层（上一月/下一月/选日）；原生 macOS 菜单（ACLIV 搜索/设置/服务/退出，编辑撤销/重做/剪贴/复制/粘贴/全选，视图搜索/设置/切侧栏）；透明标题栏 + 拖拽条 + 红绿灯定位；主要自绘可点击控件补 `aria_label` |
| 中文 IME | **未完成**：仅验证中文粘贴与中文搜索；拼音组合、候选窗、回车/Esc 组合行为待手工验证 |
| 文本选择/复制 | `TextView::selectable(true)` 已开启；跨消息选择、复制、Cmd+C 待手工验证 |
| 性能基线 | **未完成**：需用 Release 构建与现 Tauri 桌面版测 §7.3 全表并冻结 |
| macOS 打包/更新 | **未开始**：`.app`/DMG 签名公证、Sparkle 2/自研更新、失败恢复待 Wave 0 后续步骤 |

**环境发现（阻塞 CI/发布，需在 Wave 0 解决）**：

- crates.io 的 `gpui_platform_apple 0.3.0` build.rs 在未找到相邻 `gpui` 目录时会从 registry 目录执行嵌套 `cargo metadata`；首次构建等待 package cache/索引且与 rust-analyzer/其他 cargo 并发时容易阻塞。
- 本机临时在 `~/.cargo/registry/src/<index>/` 建立 `gpui -> gpui-0.3.0` 符号链接后编译通过（未写入仓库，不可作为长期方案）。
- 需确定可复现方案：固定 GPUI/GPUI Kit 的 git 版本、vendor/patch `gpui_platform_apple`，或确认 CI 干净环境是否可正常完成该 metadata 调用；在解决前不将 `acliv-desktop` 纳入 CI 必过任务。

QA 辅助环境变量（仅原型）：`ACLIV_PROTO_DEMO=1` 自动追加演示消息；`ACLIV_PROTO_BULK=5000` 注入压测消息。

### 6.3 全功能迁移实施记录（2026-12-24，原型内）

已把桌面端主要功能接入 `crates/acliv-desktop`（运行验证见截图/冒烟）：

- **索引与同步**：启动执行 `migrate_index_on_startup` + 自动补建/增量刷新；watcher 回调经 channel 驱动 UI 状态、刷新会话/详情；设置概览显示索引统计、状态、路径，提供「重建索引」「增量同步」后台动作。
- **搜索**：搜索 Modal 改为真实 `search_content`（当前来源/时间范围/相关度或最近/项目范围），空查询显示最近 4 个会话，索引错误回退会话元数据搜索；回车/↑↓/点击命中打开会话并定位到 `seq` 消息、块级高亮；支持 IME 输入、清除与 Esc。
- **设置全部页签**：通用（主题、紧凑路径、显示会话 ID、显示过程详情、折叠侧栏开关，写入 `acliv/ui-state.json`）、索引概览、历史清理、会话库、Provider 路径、关于。会话库接入 `list_indexed_sessions_page`（50/页、上一页/下一页、来源/项目过滤、打开索引会话）。Provider 路径支持编辑 Modal、选择文件夹（`rfd`）、复制、打开目录、重置。清理页接入预设/自定义日期、来源/项目多选、是否删除本地文件、扫描候选、选择/依赖校验、确认 Modal、执行与结果展示（扫描已验证，执行只走安全路径校验）。
- **会话详情动作**：复制恢复命令、终端目标下拉（按 provider 记忆）/启动、重新加载、删除确认（`delete_session` + 索引清理兜底）、复制项目路径、在 Finder/Explorer 打开；来源缺失/归档标记；过程详情折叠。
- **应用交互**：Cmd/Ctrl+K 搜索、Cmd/Ctrl+, 设置、Cmd/Ctrl+/ 折叠侧栏、Esc 关闭弹层、列表 j/k/上下切项目；Provider 资源底栏菜单（来源筛选、设置/主题入口）；`ui-state.json` 持久化（原子写入，损坏回退默认）。
- **Mermaid 放大层**：点击行内 Mermaid 图经 GPUI Action 打开 Modal，支持缩小/放大（0.5–4×）/适应/关闭，Esc/遮罩关闭；实现已编译通过，点击链路待手工确认。
- **验证**：`cargo check --locked -p acliv-desktop` 通过；UI 截图验证列表/详情/搜索（中文“迁移”1480 命中）/设置各页签/清理扫描/Provider 编辑；`cargo test --locked -p acliv-core --features desktop`（111 passed, 2 ignored）与 `cargo test --locked -p acliv-web`（3 passed）保持通过。

**仍未实现/未验证（不得宣称已迁移完成）**：

- i18n 中英切换（当前 UI 仅简体中文；`ui-state.json` 尚无 locale 切换行为）
- 自动更新的 GPUI 发布包/feed 流水线、已安装 `.app` 的端到端更新验证（更新真实性以 minisign 校验；不要求 Apple 签名/公证；实现主体见 §6.4）；Windows 功能编译/手工验证
- 会话库来源/项目过滤仍是点击循环切换，不是下拉选择菜单
- 跨消息选择复制（GPUI `TextView` 按消息文本选择；未验证跨行/跨消息）
- 删除会话/清理执行/Provider 保存重置仅在代码路径与安全校验层验证，未对真实数据做破坏性执行；需夹具测试
- 本轮新增交互（侧栏拖拽、日历弹层、进度点、隐藏工具、代码复制、透明标题栏、原生菜单、工具条动画）仅编译与部分截图验证，未逐项手工验收；本轮修改后未重新跑 Release 性能与完整 CI
- 中文 IME 拼音组合/候选窗、Release 性能基线、GPUI 自动化测试与 CI 接入

### 6.4 自动更新专项（M12/M14，2026-12-24）

**现状核对**：现有 Tauri 桌面端由 `tauri-plugin-updater` 检查 `https://github.com/occva/acliv/releases/latest/download/latest.json`，`release.yml` 生成包含 `windows-x86_64` / `darwin-x86_64` / `darwin-aarch64` 的 `latest.json`，签名密钥 `TAURI_SIGNING_PRIVATE_KEY`；`src/lib/updater.ts` 映射 `Started/Progress/Finished` 到进度 UI。当前 macOS 构建脚本支持 `--unsigned`，发布流程未看到 Developer ID codesign/notarize 步骤，因此不能假设系统级签名校验可用。

**已实现（`crates/acliv-desktop/src/update.rs` + About 面板）**：

- **独立更新 feed**：`acliv-update.json`（默认 `releases/latest/download/acliv-update.json`），不走旧 Tauri `latest.json`，避免把 GPUI 包推给 macOS<15/Intel/Windows 旧用户；旧 Tauri 清单需冻结在最后 Tauri 版本。
- **清单契约**：`format=1`、`version`、`notes`、`pub_date`、`min_os`（默认 15.0）、`targets.darwin-aarch64.{url,sha256,signature,size}`。仅支持 macOS 15+ Apple Silicon；HTTPS 校验（debug 才允许 localhost），版本用 semver 比较且拒绝降级。
- **下载/校验**：阻塞客户端流式写入暂存目录并更新进度；大小上限 256 MiB、下载完整性校验；SHA-256；Ed25519/minisign 签名（与 Tauri 的 base64-minisign 编码兼容，生钥/签名可沿用现有 `TAURI_SIGNING_PRIVATE_KEY`）。公钥解析顺序：debug 环境变量 → `option_env!("ACLIV_UPDATER_PUBKEY")` → 编译/资源注入（Tauri 移除后改为 `resources/updater-pubkey.txt`，见 §6.5）。
- **解压与包校验**：只允许普通文件/目录，拒绝绝对路径/`..`/符号链接/硬链接，上限 256 MiB 压缩包、512 MiB 解压、5 万条目；要求唯一 `.app`；校验 `CFBundleIdentifier=com.aicli.historyviewer`、`CFBundleShortVersionString` 与清单一致、`CFBundleExecutable` 存在；如编译期设置 `ACLIV_EXPECTED_TEAM_ID`，再跑 `codesign --verify --deep --strict` 并比对 TeamIdentifier。
- **安装与恢复**：仅从 `.app` 运行时可安装；校验目标目录可写后把 staged app 复制到目标旁隐藏目录，写入 `pending-update.json`，启动后台 shell helper 等待旧进程退出 → 移动旧 `.app` 为备份 → 移入新 `.app` → `open` 启动新版本；新进程启动时 `confirm_update_started()` 在版本匹配时写 `update-confirmed`，helper 看到后删除备份；30 秒内未确认则结束新进程、恢复旧 `.app` 并重开。
- **UI**：关于页新增“自动更新”卡片与状态机：Idle/Checking/Up-to-date/Available（版本、发布时间、截断 notes、更新/打开发布页）/Downloading（进度）/Ready(重启并更新)/Error（阶段、信息、可重试）、检查更新按钮；检查为手动触发（与原桌面一致）。
- **Feed 脚本**：`scripts/build-gpui-update-feed.mjs`（校验 semver/https/大小，计算 sha256，写 `acliv-update.json`，可带 release notes）。

**验证**：`cargo test --locked -p acliv-desktop update::tests` 8 项通过（feed 版本/系统不兼容/降级、拒绝非 HTTPS/无效 sha、路径穿越、Info.plist 校验、拒绝无效签名、公钥可用、本地 HTTP 拉取清单）；feed 脚本用临时文件手动验证输出字段与 sha256 一致。**未验证**：真实 minisign 签名更新包的下载/解压/安装/30s 恢复链路（缺正式 GPUI `.app` 与正式 feed；不要求 Apple Developer ID 签名/公证）、About 面板运行时状态截图。端到端需在干净 macOS 15+ 机器安装旧 `.app` 后验证。

**仍需补齐/注意**：

1. **Apple Developer ID 签名/公证确认不存在**：不把 codesign/notarize 作为自动更新前提；更新真实性由应用侧 minisign（Ed25519）校验保证，`ACLIV_EXPECTED_TEAM_ID` 校验路径保持休眠/可选；未签名/未公证的 `.app` 的 Gatekeeper 限制与旧分发方式一致。
2. **GPUI 发布流水线与 Tauri 下线已完成（2026-12-25，§6.5）**：`release.yml` 已改为 GPUI macOS 流水线；`build-release-macos.sh`、`build-gpui-update-feed.mjs`、`acliv-release-tool` 已接入；旧 Tauri 桌面壳、`tsconfig` 以外的前端 Tauri 依赖与 npm 包已移除。仍需用真实 Release Secret 跑一次远端流水线。
3. `ACLIV_UPDATER_PUBKEY` 发布构建注入；移除对 `tauri.conf.json` 公钥的读取。
4. 旧 Tauri `latest.json` 冻结策略需写进最终 GPUI release workflow；旧用户手动卸载/安装新版，不在应用内迁移旧数据。
5. 下载使用阻塞 `reqwest` 放在 `background_spawn`；应评估长下载占用 GPUI 后台线程，必要时改专用线程+channel。
6. helper 对只读安装目录/多用户/进程锁的处理依赖“目标目录可写”预检；/Applications 无权限时 UI 直接报错，不做提权。
7. 关于页 notes 当前为纯文本截断；进度无取消/暂停；无自动定时检查（不要求）。beta/独立 update channel 已确认不做，仅 release 单渠道（见 §6.8.1）。

### 6.5 最终切换：Tauri 下线与 GPUI 发布流水线（2026-12-25）

> 历史状态记录：本节中的 `crates/acliv-web` / `crates/acliv-desktop` 路径是当时命名；最终目录结构与验收口径以 §6.6–§6.8 和仓库实际内容为准。

- **工作区移除 Tauri**：删除 `src-tauri/`（Tauri 桌面壳、`tauri.conf.json`、commands、capabilities）；Web 服务迁到 `crates/acliv-web`；`crates/acliv-desktop/assets/` 接管图标 `icon.icns`/`icon.ico`/`icon.png` 与 `updater-pubkey.txt`；`update.rs` 改为 `include_str!` 公钥文件。根 `Cargo.toml` 成员：`acliv-core`、`acliv-desktop`、`acliv-release-tool`、`acliv-web`。
- **前端去 Tauri**：`package.json` 删除 `@tauri-apps/api`/`plugin-process`/`plugin-updater`/`@tauri-apps/cli` 与 `tauri` 脚本，`npm run web:start|build` 指向 `crates/acliv-web`；`src/main.ts` 固定 `dataset.runtime='web'`；`src/lib/api.ts` 移除 `invoke`/`tauriAdapter`/`isTauriRuntime`；`src/lib/updater.ts` 删除；`App.svelte` 移除 Tauri `listen`、桌面更新代码与 `data-tauri-drag-region`；`vite.config.ts` 移除 `TAURI_*` 分支。Web 功能由 Svelte 保持。
- **发布产物与签名**：新增 `crates/acliv-release-tool`（`minisign 0.7`，兼容现有 minisign secret/public key，环境变量统一为 `ACLIV_SIGNING_PRIVATE_KEY[_PASSWORD]`）；`scripts/build-release-macos.sh` 构建 release、组装 `ACLIV.app`（Info.plist 校验 15.0/`com.aicli.historyviewer`）、生成 `.app.tar.gz`、DMG、`.sig` 与 `acliv-update.json`；`scripts/build-gpui-update-feed.mjs` 已有。`scripts/build-release.ps1`、`publish-release.ps1` 删除。
- **GitHub Actions**：`.github/workflows/release.yml` 改为 GPUI macOS（`macos-15`、校验 arm64、`cargo build --release`、打包/签名、上传 `release/vX/*`、发布 `.tar.gz/.sig/.dmg/acliv-update.json`，不生成 `latest.json`）；`ci.yml` 桌面 job 改为 macOS（core/desktop/release-tool check + core/desktop test），web job 使用新 crate 路径与 tests；`docker-release.yml`/`deploy/Dockerfile`/`.dockerignore`/`.gitignore` 同步 workspace 新路径。
- **工具链/版本**：`sync-version.*`、`assert-version.*` 覆盖 4 个 Rust crate 的 manifest/lock 与 package；`.cargo/config.toml` 删除（target 回到根 `target/`）；`AGENTS*.md`、`README.md` 和 release automation skill 更新。

**验证结果（2026-12-25）**：
- `npx svelte-check`：0 errors / 0 warnings；`npm run build` 通过；`npm run check` 的非 Tauri 分支未运行（脚本已移除）。
- `./scripts/check.sh --scope local`：svelte-check + core check + desktop check + release-tool check 通过。
- `cargo test --locked -p acliv-web`：3 passed；`cargo test --locked -p acliv-desktop update::tests`：8 passed；`cargo test --locked -p acliv-release-tool`：1 passed（生成的 minisign 签名被应用侧 `minisign_verify` 接受）；`./scripts/assert-version.sh 1.0.30` 通过。
- `scripts/build-release-macos.sh --version 1.0.30 --allow-dirty --skip-sign --skip-dmg --binary target/debug/acliv-desktop`：实际生成 40 MiB `.app.tar.gz` 与 DMG（`hdiutil`），plutil 校验 Info.plist 字段正确（仅缺签名/feed）。
- workflow YAML 通过 Ruby YAML 解析；`rg -i tauri` 在源码/配置/脚本只剩签名环境变量兼容名与 `Cargo.lock` 中 `gpui_platform_linux`/`gpui-fast-linux` 传递的 Windows 通知 crate `tauri-winrt-notification`（不是 Tauri 应用依赖；Linux target 树，可用 `cargo tree -i notify-rust` 查看）。

**未验证/风险**：
- GitHub `macos-15` runner 是否确为 arm64 未在远端运行；workflow 已加 `uname -m` 断言。
- 没有在真实 macOS 安装版上跑过“构建 Release tag → GitHub Actions → GPUI 更新下载/验签/替换/失败回滚”。
- 旧 Tauri `latest.json` 冻结仍依赖发布流程不要上传它；若需要旧版本提示/保留最后一次 Tauri 下载链接，需在 workflow 中额外处理。

### 6.6 最终目录落盘：根 GPUI 项目 + `web/`（2026-12-25）

- **根目录成为 `acliv-desktop` Cargo 包 + workspace**：`Cargo.toml` 同时声明根包 `acliv-desktop`（`[[bin]] name="acliv"`）与 workspace 成员 `crates/acliv-core`、`crates/acliv-release-tool`、`web/backend`；`cargo run` 直接启动 GPUI，release 产物 `target/release/acliv`。
- **GPUI 模块化**：
  - `src/main.rs`：模块声明、actions、macOS native 菜单、窗口启动入口；
  - `src/app.rs`：状态类型、`PrototypeApp` 状态/逻辑、`services::update` 编排；
  - `src/services/update.rs`：更新检查/下载/校验/安装 helper；
  - `src/ui/`：`mod.rs`（共用 helpers/imports）、`shell.rs`（`Render`/根布局）、`sidebar.rs`、`conversations.rs`、`detail.rs`、`search.rs`、`settings.rs`、`sessions.rs`、`cleanup.rs`、`modals.rs`、`markdown.rs`（Mermaid plugin/renderer）；
  - `src/config.rs`、`src/theme.rs`、`src/platform.rs`；资源迁到 `resources/icons/` 与 `resources/updater-pubkey.txt`。
- **Web 归入 `web/`**：`web/frontend/`（Svelte/Vite 包、`package.json`/`package-lock.json`/`src`/`public`/configs）与 `web/backend/`（`acliv-web` Axum REST/Auth crate，依赖 `../../crates/acliv-core`）。`web/backend/src/main.rs` 的 `resolve_frontend_dist()` 优先查找 `web/frontend/dist` 并保留 `dist`/`../frontend/dist` 以适配 Docker 与开发运行。
- **`deploy/` 保留在根**：不破坏 `https://raw.githubusercontent.com/occva/acliv/master/deploy/install.sh` 兼容 URL 与旧容器更新命令；Dockerfile 改为从 `web/frontend`、`web/backend` 构建，运行镜像仍为 `/app/acliv-web` + `/app/dist`。
- **脚本/CI/Docs**：`scripts/check.sh/.ps1`、`sync-version.sh/.ps1`、`assert-version.sh`、`build-release-macos.sh`、`.github/workflows/ci.yml`、`docker-release.yml`、`release.yml`、`.dockerignore`、`README.md`、`AGENTS*.md`、release skill 更新为根桌面包 + `web/` 路径；删除无调用方的 `scripts/build-frontend.mjs`；根 `package.json`/`node_modules` 移除。


### 6.7 功能补齐与验证（2026-12-25）

- **i18n 中英文切换**：`UiState.locale` 持久化 `zh`/`en`；设置 → 通用语言下拉与原生菜单即时切换，运行时格式化/列标题/输入占位符同步更新；清理共享核心常见跳过/错误原因在桌面 UI 做英文映射。模块本地英文表实现见 `src/i18n.rs` 与各 `*_T` 表。
- **历史清理**：自定义日历支持相邻月份、禁用未来日期、方向键/Enter/Esc、清除与今天，选日期联动修正起止顺序与校验；候选列表支持展开项目、依赖、文件路径/大小、归档与文件删除限制；结果页补删数据库会话/消息、文件数、数据库大小前后、`pending_db` 提示、全部错误项与失败来源横幅；扫描结果头英文文案自动换行。
- **应用图标（Wake 对齐）**：`resources/icons/icon.png` 是唯一图形源（1024×1024，标准 824px 圆角主体居中、无投影/半透明外晕），嵌入 `APP_ICON_PNG`（关于页、运行时 Dock 兜底共用）；`scripts/generate-macos-icns.sh` 从它生成 `icon.icns`，按 Wake 的做法省略 16/32px 档，防止新版 macOS 给透明圆角小图标补灰底，系统从 64px（`icon_32x32@2x`）缩。macOS 开发统一走 `scripts/run-dev-macos.sh` 构建并打开 `target/acliv-dev-*/ACLIV.app`（ad-hoc 签名、同一 bundle id/Info.plist/icon.icns），Finder/Dock/菜单身份与正式版一致；`cargo run` 无 bundle 时仍由 `NSApplication.setApplicationIconImage` 兜底 Dock 图标。已移除旧 `resources/icons/icon.ico`，不依赖 Tauri 图标/打包逻辑。2026-12-25 用 `NSWorkspace.icon(forFile:)` 实渲染复核：此前透明圆角源带非正方形投影会被 macOS 27 套上一层灰底板并缩小（与正式版历史问题一致）；换成标准 824/1024 无投影透明源后，系统 mask 与打包 bundle、Dock 运行时图标一致，无额外灰底。剩余差异仅是源图 1024 raster 而非 Wake 的 SVG 矢量；有 SVG 时替换 `icon.png` 后重跑脚本即可。
- **搜索命中高亮与来源范围开关**：恢复后端 `<mark>` 词级标记，严格转义其他片段后经 `TextView::html` 渲染黄色高亮；搜索筛选行新增仅图标 `Layers` 按钮，可在“当前来源 / 全部来源”间切换（`UiState` 不持久化，每次打开搜索重置；保留时间/项目/排序过滤，并同步作用于最近会话、元数据 fallback 与核心搜索）。开启“全部来源”后，每条结果前置图标切换为该结果的 provider 品牌图标，底部来源指示替换为 `Layers + 全部来源 / All sources`；当前来源模式保持消息气泡图标和当前 provider 标签。
- **搜索范围性能实测（2026-12-25）**：只读副本索引（696 MB；全索引 781 会话/307,049 条消息，Claude Code 44 会话/17,454 条消息），release 下 `search_content(limit=50)` 三轮中位数，当前来源 → 全部来源：`settings` 2.9→6.4 ms（3→566 条）；`error` 4.6→5.5 ms；`the` 6.8→6.8 ms；`mcp` 10.5→10.9 ms（129→4365 条）；`删除` 7.8→7.0 ms（88→2887 条）。短 CJK 无 FTS 命中的 substring fallback `龘` 从 49.6 ms 增至 813.5 ms（三轮最大 3088 ms），是主要性能退化点；查询在后台线程执行，不阻塞 UI，但仍显示“搜索中…”。运行时实测当前来源（3 条结果、消息气泡图标、Claude Code 底部来源）切换后变为 567 条结果、每条结果使用所属 provider 图标、底部显示 `Layers + 全部来源`，高亮与图标 active 背景保留。
- **验证**：`cargo check --locked -p acliv-desktop`、`cargo test --locked -p acliv-desktop`（8 passed）、`cargo build --release --locked -p acliv-desktop` 通过；隔离目录启动实测英文/中文切换与持久化、清理日历（方向键/Enter/日期联动）、候选展开、来源失败横幅、搜索 `<mark>` 高亮截图。未执行真实清理删除/结果页破坏性操作；跨消息复制、comfortable/compact 面板布局、消息时间戳点击开关仍不在本轮范围。
- **补齐面板布局与系统语言（2026-12-25 后续）**：`UiState.paneLayout`（`comfortable`/`compact`）写入 `ui-state.json`；通用设置提供「面板：舒适/紧凑」分段选择。comfortable 保持圆角带边主面板和 8px 外留白，compact 改为全出血主面板、8px 外留白取消并显示侧栏右分隔线，拖拽手柄指示条随布局切换。首版缺省 locale 改为系统语言检测（仅 `zh*`→中文、`en*`→英文，其余/缺失回退英文），手动选择仍持久化优先。
- **后续验证**：`cargo test --locked -p acliv-desktop`（11 passed，含新增中英文 locale 标签/回退测试）与 `cargo build --release --locked -p acliv-desktop` 通过；隔离数据启动无 `ui-state.json` 时已按系统语言（本机 `zh-Hans`）进入中文界面；实机打开设置通用页显示面板分段控件，切到「紧凑」后 `ui-state.json` 写入 `"paneLayout":"compact"` 且界面切换为全出血布局。
- **单实例锁（2026-12-25 补）**：新增 `src/single_instance.rs`，`main` 在创建 GPUI 应用前按 `acliv_core::paths::app_data_dir()` 打开 `instance.lock` 并调用 `File::try_lock`；持有锁至进程结束。第二实例对同一数据目录打印 `acliv: already running for this app data directory` 后正常退出，不初始化 UI；锁错误只警告不阻止启动。`cargo test --locked -p acliv-desktop`（12 passed，含同进程互斥/释放单测）通过；独立数据目录实测第二实例立即退出、首进程退出后可重新启动。跨消息选择/复制确认不需要，保留单消息选择与代码块复制按钮。

### 6.8 范围、降级、延期与未实现项（2026-12-25，权威口径）

本节取代前文中与本节约定的签名/公证、未完成项汇总等冲突表述；历史实验记录仍保留在 §6.2–§6.7 供追溯。

#### 6.8.1 明确不做或已接受差异（不计入缺口）

- **仅 Web 的能力不迁 GPUI**：登录鉴权、浏览器路由、Web 轮询、Web 更新检查、共享服务器提示、响应式窄屏布局继续由 Svelte + Axum 提供（§1.1.3）。
- **逐像素复刻 WebView**：接受 L1 高保真下的字体光栅化、原生控件、模糊/滚动条等允许差异（D1）。
- **富内容只做子集**：Markdown 内联 HTML 尽力渲染、不做通用 CSS/JS、不引入 WebView；Mermaid 仅需支持范围内渲染，其余降级并记录差异（D9）；词级搜索高亮无法可靠映射时允许退回块级（§5.1）。
- **旧 Tauri 关系从简**：不检测/卸载旧 Tauri、不导入旧 WebView/localStorage、不做 Tauri 回滚/升级兼容；只沿用框架无关的 `config.json`、`search.db` 与会话文件（D6/D7）。
- **平台范围**：macOS 15+ Apple Silicon 为唯一发布目标；Linux 仅 Web/Docker，不做原生桌面；Windows x64 仅要求实现功能、通过开发构建/测试与功能走查，不构建安装包、不提供 Windows 更新链路（D3）。
- **偏好与运行态约定**：UI 偏好在 GPUI 首次运行使用默认值，不导入旧值；详情滚动位置仅进程内保留，重启不恢复（D7）。
- **更新交互边界**：当前要求是手动检查更新、应用内下载校验后替换整包、失败可恢复上一版本；后台定时轮询、下载取消/暂停、Windows 更新不属于现有要求（D6、M14）。更新真实性由 minisign 保证，不要求 Apple Developer ID 签名/公证作为自动更新前提（§6.4）。
- **已确认不做**：消息时间戳点击显示/隐藏（用户确认暂不做；旧功能清单未删除，后续若重新纳入需单列）。
- **跨消息选择/复制正式接受降级**：仅需单条消息 `TextView` 选择复制及代码块「复制代码」动作；不做跨多条消息的拖选/合并复制（D17 的该项差异按本口径接受，D1/D17 其余功能不变）。

接受差异仍需落地**差异清单、夹具或手工验收证据**；“允许降级”不等于“可以不验收”。

#### 6.8.2 延后但仍属发布硬门禁（未完成，不得算作豁免）

- macOS 干净机器安装、启动、从上一 GPUI 版本升级、更新失败恢复与卸载验收；
- 真实 Release 流水线、正式 feed/签名更新包端到端更新、旧 Tauri 更新源冻结/发布说明；
- Windows x64 开发构建、编译/测试与功能走查（当前 CI 桌面 job 仅 macOS，需补 Windows 开发验证）；
- macOS/Windows 中文 IME 拼音组合、候选窗、Enter/Esc 手工验证；
- AccessKit 语义/键盘路径补全及 macOS VoiceOver、Windows 讲述人抽验（D10，最后阶段执行）；
- Release 性能基线（冻结 §7.3 门槛）、视觉差异清单与 Markdown/Mermaid 夹具对照；
- 破坏性路径的夹具端到端：清理执行/文件删除、删除会话、Provider 保存/重置；
- Web Docker 构建/回归与远端 CI；GPUI headless 交互测试与 CI 接入；
- 许可合规清单与 `NOTICE`（M15）；
- 搜索短 CJK substring fallback 的已知性能退化（`龘` 实测 813.5 ms，最大 3088 ms）在性能门槛冻结时定案优化或书面接受。

交付状态另记：迁移改动在提交合入前不视为完成；该条属于交付流程，不是功能需求。

#### 6.8.3 功能口径确认结果（待确认项已清空）

**已确认并完成（不再列缺口）**：

- `paneLayout` 补齐 comfortable / compact 两种布局（`UiState.paneLayout` 持久化，设置通用页可切，compact 使用全出血主区与侧栏分隔线）；
- 系统 locale 检测仅支持中/英，无法识别或缺失来源时统一回退英文，用户手动选择仍持久化；
- 进程级单实例锁：按应用数据目录（尊重 `ACLIV_APP_DATA_DIR`）在 `instance.lock` 上加 OS 文件锁；锁被存活进程持有时第二实例打印提示并退出，进程退出/崩溃自动释放。不同数据目录仍可并行，符合开发/测试隔离要求。

**已确认不做/接受降级（不计入缺口）**：

- beta/独立更新渠道：不做，仅维护 release 单渠道（覆盖 M14/D15 的 beta 计划）；
- 消息时间戳点击显示/隐藏：不做；
- 跨消息选择/复制：不需要，接受仅支持单条消息内选择复制 + 代码块「复制代码」的降级。

**剩余待确认项：无。** 发布验收硬门禁仍见 §6.8.2。

## 7. 测试与验收

### 7.1 自动化

- 核心库：沿用并补充现有 Rust 单元/集成测试；环境变量相关测试串行。
- GPUI 状态模块：为列表过滤/分页、请求竞态丢弃、清理选择与分组、搜索选择、配置读写补纯逻辑单元测试。
- GPUI 交互：能用测试驱动覆盖的弹窗/列表/搜索键盘路径做 headless 测试；无法覆盖的原生像素与系统交互走手工验收。
- Web 回归：`cargo test --locked --manifest-path src-tauri/web/Cargo.toml`（迁移后按 workspace 路径调整）、`npm run build`、受保护路由与登录接口 smoke（参照 AGENTS）。
- 核心与桌面共享代码改动后，同时运行桌面与 Web 两侧相关测试。

### 7.2 手工矩阵

| 维度 | 覆盖 |
| --- | --- |
| 平台 | macOS Apple Silicon（arm64），最低 macOS 15 Sequoia；Windows x64 仅开发构建功能验证（不打包）；Linux 仅 Web（Docker） |
| 设置 | 中文/英文；dark/light；侧栏宽度/折叠；面板布局；显示开关 |
| 输入 | 中文输入法（拼音）输入搜索词与路径；复制粘贴；键盘 Tab 导航；Esc 关闭 |
| 数据 | 空库、超大库、缺失 provider 目录、不可读文件、索引未就绪/损坏、同步进行中 |
| 详情 | 超长会话（万级消息）、Markdown fixture、所有支持 Mermaid 类型、工具调用嵌套/错误、source 缺失；列表外会话可通过搜索结果直接打开 |
| 清理 | 无候选、候选量大、文件删除保护、部分失败、扫描失败、确认取消 |
| 更新 | 最新版（`current`）、有新版、离线、下载/校验失败、替换失败、重启后版本确认、更新失败恢复上一 GPUI 版本；旧 Tauri 用户按发布说明卸载重装（新版不依赖旧数据） |
| 视觉回归 | 固定窗口 1200×800、1600×1000、800×600 × dark/light × zh/en × 列表/详情/搜索/设置/清理；与 Tauri 版截图逐页对照，差异必须在 D1 允许清单内 |
| 快捷键 | Cmd/Ctrl+, 设置与 Cmd/Ctrl+/ 折叠侧栏在输入框聚焦时仍生效（现状先于输入框判断）；Cmd/Ctrl+K、j/k/方向键在输入框聚焦时禁用；Esc 在输入法组合时不触发；输入法候选窗正常 |
| 升级/卸载（macOS） | 全新安装、从上一 GPUI 版本升级、更新失败恢复上一版本、卸载干净；已装旧 Tauri 的机器：用户手动卸载旧版后安装新版，新版不读取旧 WebView 数据、不做历史兼容，核心数据（`search.db`/`config.json`）继续可用 |
| 并行数据隔离 | 开发/测试使用 `ACLIV_APP_DATA_DIR` 隔离目录，确认不写入正式 `search.db`/`config.json`；破坏性测试只针对 fixture 副本 |
| 搜索行为 | 空查询最近 4 条、180ms 防抖、当前来源范围、全部/当前项目、元数据回退、IME 组合守卫、上下循环选择 |
| Windows 功能验证 | Windows x64 开发构建可运行：列表/详情/搜索/清理/终端/文件管理器/目录选择等功能走查通过（不构建发布包） |
| 可访问性（最后阶段） | 仅用键盘完成搜索、打开会话、切换设置、执行删除确认；macOS VoiceOver 与 Windows 讲述人抽验主要控件可读可操作（Wave 7 收尾执行，未通过不进稳定版） |

### 7.3 量化性能目标（Wave 0 测量后冻结）

以下为初始建议值（[INFERENCE]，尚未实测），Wave 0 用 Tauri 桌面版基线校准后冻结：

| 指标 | 建议目标 |
| --- | ---: |
| 已就绪索引下冷启动至首屏可操作 | ≤ 1.5s |
| 已缓存会话切换 | ≤ 100ms |
| 万条消息会话首屏可读 | ≤ 500ms |
| 60Hz 滚动帧时间 P95 | ≤ 16.7ms |
| 主线程连续阻塞 | 尽量 ≤ 50ms |
| 搜索结果展示 P95（不含 180ms 防抖） | ≤ 300ms |
| 连续切换 100 个会话 | 缓存达到上限后内存趋于稳定 |
| 空闲 CPU | ≤ 1% |
| 常驻内存 | 不高于现有桌面版基线 |
| 安装包体积 | 记录并对比现有 DMG；作为收益/成本指标 |

固定数据集（脚本生成并提供 fixtures）：

| 数据集 | 用途 |
| --- | --- |
| 空数据库 | 首次启动、初始化 |
| 1,000 个会话 | 日常使用 |
| 10,000 个会话 | 大型列表 |
| 100,000 个会话 | 索引与搜索扩展性 |
| 单会话 10,000 条消息 | 消息虚拟化 |
| 单条超长代码消息 | Markdown 与代码高亮 |
| 多张复杂 Mermaid 图 | GPU、图片与缓存 |
| 持续写入中的会话 | watcher、增量刷新、滚动跟随 |

测量约定：Release 构建；相同硬件、相同数据集；Tauri 对比需统计完整应用资源占用（包含 WebView 相关进程）；每项多次采样取 P50/P95；结果写入 Wave 0 报告。

### 7.4 跨端行为一致性

两端共享核心，但传输层与部分交互有意保留差异。需要写成对照用例并在测试中固定：

- 搜索：空查询/参数校验（桌面返回空结果，Web 校验非空）、结果上限 50、180ms 防抖、当前 source 范围、全部/当前项目、元数据回退；
- 清理：Web 共享模式文案与桌面设备模式文案；扫描/执行结果字段一致；
- 错误映射：桌面 `Result<_, String>` 与 Web `AppError`（含索引错误 HTTP 映射）各自保留；
- 日期/时间范围：本地时区与服务端时间偏移字段（`server_now_ms`/`server_timezone_offset_minutes`）计算一致；
- 会话详情滚动与列表位置：桌面进程内会话状态，Web 保持浏览器行为；
- provider 路径：两端都有文本编辑/重置/复制，桌面额外提供选择目录/打开目录。

## 8. 风险台账

| 风险 | 影响 | 缓解 |
| --- | --- | --- |
| GPUI 仍为 pre-1.0，API 变动 | 升级成本、返工 | 锁定版本；UI 自建薄封装层；按 Wave 小步升级并验证 |
| GPUI Kit 依赖 `gpui-pre` 快照与可选 `gpui-fast` 双后端 | 生态分叉、依赖冲突 | 优先只用 GPUI Kit 默认后端并通过其统一入口引用 GPUI，不额外引入不同版本 Zed GPUI；固定版本；检查 GPUI 类型体系/平台/渲染相关依赖是否重复冲突（不强制全部普通依赖单版本）；不启用 `gpui-fast` |
| 新旧版本并行写同一数据目录 | 索引/删除/清理业务不一致，损坏数据 | 开发/测试强制 `ACLIV_APP_DATA_DIR` 隔离；破坏性测试用 fixture 副本；GPUI 单实例锁；发布要求先卸载旧 Tauri；§3.2 |
| 真实收益不足（性能/体积未达预期） | 双 UI 维护成本无回报 | Wave 0 纵向原型 + 基线对比作为门禁；不达标按 §8.1 停止/回退到 Tauri+Svelte |
| Mermaid 类型/样式覆盖不足 | 详情展示降级 | 先抽样统计；支持清单内原生渲染；其余源码+错误 fallback；放大/缩放自实现并单独验收 |
| 内联 HTML / CSS 内容在 Markdown 中保真度下降 | 个别会话排版变化 | 抽样统计 HTML 使用频率；确定保留子集与降级策略，并在文档记录差异 |
| CJK 字体与中文输入法问题 | 中文用户不可用 | 系统字体优先（D8）；macOS/Windows 中文 IME 手工验证；把缺字与候选窗问题列为 Spike 退出条件 |
| 作者/维护者 Rust UI 经验与迭代速度 | 周期拉长 | 先做 Wave 0–2 校验速度；用 GPUI 热重载/示例降低试错；保持 Web 端独立可用 |
| 打包/更新迁移复杂 | 发布阻塞、更新失败不可恢复 | 尽早确定 M14 方案（优先评估 Sparkle 2）；Wave 0 验证完整 `.app` 替换与失败恢复；更新真实性以 minisign 校验（不要求 Apple 签名/公证）；旧 Tauri 更新源冻结，旧用户卸载重装；仅 macOS 发布 |
| 双 UI 长期漂移（桌面 GPUI + Web Svelte） | 功能不一致 | Svelte 仅保留 Web 端且保持现状；桌面新功能不默认同步到 Web；共享核心 API 与数据结构；跨端差异写入测试用例 |
| 可访问性不足 | 键盘/读屏用户体验差 | 键盘路径每 Wave 验收；Wave 7 收尾统一补 AccessKit role/label/action 并做 macOS VoiceOver / Windows 讲述人抽验（D10） |
| Linux 桌面依赖（Vulkan/Wayland/X11） | 无法覆盖现有 Docker Web 之外的 Linux 桌面需求 | 已确认 Linux 仅 Web/Docker，不做原生桌面（D3）；Web 部署继续作为 Linux 方案 |
| CI 构建时间与平台依赖（Metal/Xcode/MSVC） | 反馈变慢 | 增加缓存与并行；GPUI 桌面 job 独立于 Web job；避免在核心层引入平台依赖 |

### 8.1 停止/回退条件

出现下列任一情况，停止继续投入并重新评估（可停在 Tauri + Svelte 现状）：

1. Wave 0 纵向原型无法在真实会话上稳定完成：万级消息滚动/内存不达标、Markdown/Mermaid 频繁整页失败、中文 IME 不可用、文本选择/复制不可用；
2. Wave 0 基线显示 GPUI 版在启动/内存/交互上没有实质收益，或安装包/构建成本明显高于预期；
3. macOS 打包/更新（Sparkle 2 或自研，minisign 验签与失败恢复）在 Wave 0 无法走通且无可行替代方案；
4. 估算或实际进度超出可接受范围（Wave 0 后按 18k–35k 行估算复评）；
5. 可访问性在 Wave 7 无法达到现有桌面基本能力且无法补齐。

## 9. 决策记录

### 9.1 已确认（2026-12-24）

| 编号 | 决策项 | 结论 |
| --- | --- | --- |
| D1 | 视觉验收级别 | **L1：原生高保真还原**。GPUI 常规样式可翻译；接受字体光栅化、原生控件、滚动条/模糊等浏览器特有渲染差异，并按允许差异清单验收 |
| D2 | 组件实现路线 | **自定义视觉组件为主**（布局、侧栏、会话卡片、消息气泡、工具调用、进度导轨、搜索结果样式）；**优先复用 GPUI Kit/`gpui-base`** 的文本输入、IME、文本选择/复制、焦点管理、日期选择器、虚拟列表与 Markdown 基础渲染（§3.4） |
| D3 | 平台范围 | **macOS 仅 Apple Silicon（arm64），最低系统版本 macOS 15 Sequoia；取消 Intel x64 构建机与产物。Windows x64 仅实现功能并开发构建/测试，不构建安装包、不发布。Linux 仅 Web（Docker），不做原生桌面** |
| D5 | Svelte 清理 Tauri 依赖时机 | **Wave 7 统一清理** |
| D6 | 桌面更新与旧 Tauri 用户关系 | **GPUI 首版 macOS 直接应用内更新替换，不做"提示下载"中间态**；技术实现 Wave 0 确定（优先评估 Sparkle 2，备选自研完整 `.app` 更新器），更新失败保留/恢复上一可用 GPUI 版本。**旧 Tauri 用户直接卸载旧版、安装 GPUI 新版；不检测/不自动卸载/不兼容旧更新通道，不做过渡提示版**。旧 Tauri 更新源冻结在最后版本，不推送 GPUI 产物；Windows 本轮不打包 |
| D7 | 配置迁移与历史兼容 | **首版不导入旧 localStorage，UI 偏好重置为默认值；不保留 Tauri WebView 数据，不做历史兼容/不提供回滚到 Tauri 的路径**；旧 Tauri 的 WebView 数据由用户卸载旧应用或系统清理，新应用不读取。沿用与框架无关的核心数据：`acliv/config.json`（provider 路径覆盖）、`acliv/search-index/search.db`、会话源文件；新增 `ui-state.json` 与并行开发用 `ACLIV_APP_DATA_DIR`。重置清单见 §10.2 |
| D8 | 字体策略 | **先用系统字体**（macOS SF/PingFang，Windows Segoe UI 等）；出现缺字再评估内置 Noto Sans CJK |
| D9 | 富内容策略 | **Mermaid：与 Zed 的解析/渲染支持范围保持一致**（`mermaid-rs-renderer` → SVG → 光栅化缓存/缩放，已验证；不要求 mermaid.js 全类型与逐像素一致，未支持类型按 Zed fallback）；**Markdown 内联 HTML：可接受，尽力渲染、能做多少做多少**，参考 Wake 渲染组织与 Zed HTML 子集（`html5ever`），不做通用 CSS/JS，差异记录，不引入 WebView |
| D10 | 可访问性目标 | **对齐现有桌面能力**：主要交互控件具备 AccessKit role/name/state/action 与键盘/焦点管理，可被 macOS VoiceOver / Windows 讲述人识别；**最后阶段（Wave 7 收尾、发布前）统一实现与验证**，Wave 2–6 仅保留键盘路径和必要基础标注，不通过不进稳定版 |
| D11 | 窗口外观 | **先验证复刻隐藏标题栏 + traffic light 定位**（Wake 已有同类 GPUI 实现可参考），不支持则采用标准标题栏 |
| D16 | 键盘与快捷键 | **保留现有快捷键**（§10.3）；原生菜单栏快捷键按需补充 |
| D17 | 功能完整性 | **不简化、不删除现有任何功能**；桌面端与 Web 端分别完整保留现有功能集合（§1.1）；纯原生 GPUI 的限制项及处理方式见 §1.2 |
| D18 | 应用标识与非功能改动 | **沿用 bundle identifier `com.aicli.historyviewer`、应用/可执行名 `acliv`、数据目录 `acliv/`、`config.json`、`search.db` 路径与 schema**；除迁移必需外不做非功能性改动，不顺手重命名/重组无关模块 |

### 9.2 已按默认值确认（2026-12-24）

| 编号 | 决策项 | 结论 |
| --- | --- | --- |
| D4 | Web 端定位与功能策略 | **Svelte 仅用于拆分后的 Web 端**；保持现有 Web 全部功能与实现不动；桌面新功能不默认同步到 Web（后续按需再定） |
| D12 | 依赖与后端选择 | `gpui` + `gpui-kit`（Apache-2.0；固定版本与对应 `gpui-pre` 快照）；优先通过 GPUI Kit 统一依赖入口引用 GPUI，不额外引入不同版本 GPUI；不启用 `gpui-fast` 除非性能数据支持；最低 Rust 版本随 GPUI 升级调整；升级时复验 IME/文本选择/焦点/日期/虚拟列表/TextView 兼容清单。Wake（`gpui` + `gpui-component` 固定 git rev）可作版本参考 |
| D13 | 性能目标 | Wave 0 测量 Tauri 基线并按 §7.3 表格冻结量化目标（固定数据集、P50/P95、Release、完整进程内存统计）；未达标按 §8.1 评估停止 |
| D14 | 日志与诊断 | 沿用现状：debug 构建输出日志，release 不落盘；后续按需加文件日志 |
| D15 | 发布节奏与切换条件 | GPUI 测试构建并行开发时使用独立数据目录；不建 beta/独立更新渠道，仅 release（用户确认，见 §6.8.1）；功能对齐 + D1/D3/性能/可访问性验收后切换，Wave 7 删除 Tauri 桌面代码与依赖 |

### 9.3 待 Wave 0 验证的技术实现（产品与 UX 决策已冻结）

产品范围、用户体验与功能取舍已冻结；下列实现方案尚未定案，由 Wave 0 结果决定，不影响需求基线：

- macOS 更新技术：Sparkle 2 vs 自研完整 `.app` 更新器，及失败恢复上一 GPUI 版本的实现；
- GPUI Kit `MessageScroller`、`TextView`、`MarkdownPlugin` 的实际 API 与限制、Mermaid 插件可用性；
- Markdown 内联 HTML 子集渲染范围与图片加载策略（安全默认值见 §5.2）；
- 中文 IME、字体族映射与透明标题栏/traffic light 能力；
- 打包/更新（minisign 签名/校验）工具链与 arm64 CI runner；Developer ID 签名/公证当前不是前提（§6.8）；
- 量化性能基线（§7.3）与纵向原型是否达到 §8.1 停止条件。

## 10. 附录

### 10.1 现有 23 个 Tauri command 去向

| Command | GPUI 去向 |
| --- | --- |
| `list_sessions` | M4 → 核心 |
| `list_provider_paths` / `set_provider_path` / `reset_provider_path` | M3 → 核心 |
| `pick_provider_directory` | M3/M13 原生目录选择 |
| `rebuild_search_index` / `refresh_search_index` / `get_search_index_status` / `has_search_index_changes` | M9 → 核心 |
| `search_content` | M8 → 核心 |
| `list_indexed_sessions` / `list_indexed_sessions_page` / `list_indexed_projects` / `list_indexed_sessions_by_source_paths` | M4/M9 → 核心 |
| `get_indexed_session_messages` / `get_session_messages` | M5 → 核心 |
| `delete_session` | M5 → 核心 |
| `scan_history_cleanup` / `execute_history_cleanup` | M10 → 核心 |
| `get_app_version` | M12 |
| `resume_targets` / `launch_session_terminal` | M5/M13 → 核心 terminal |
| `open_in_file_explorer` | M3/M13 → `acliv-desktop::platform`（不是 core） |
| 事件 `search-index-sync` | M0 watcher 回调 → M9 状态更新 |

### 10.2 首版重置的 UI 偏好（D7）

原 localStorage 键迁到 `acliv/ui-state.json`；首版不导入旧值，缺失即用下列默认值。**仅重置这些 UI 偏好；与框架无关的核心数据（搜索索引 `search.db`、provider 路径覆盖 `acliv/config.json`、会话源文件）保留并可继续使用。** 旧 Tauri WebView 数据（localStorage/缓存）不保留，由用户卸载旧应用或系统清理。

| 原存储位置 / 键 | 含义 | GPUI 首版处理 |
| --- | --- | --- |
| localStorage `theme` | 明暗主题 | 持久化，默认 `dark` |
| localStorage `acliv:locale` | 语言（zh/en） | 持久化，默认按系统 locale 检测（仅 `zh*`/`en*`，其它语言或无来源回退 `en`） |
| localStorage `source` | 当前 provider 来源 | 持久化，默认自动选首个可用来源 |
| localStorage `acliv:pane-layout` | 面板密度 | 持久化，默认 `comfortable` |
| localStorage `acliv:project-list-path-mode` | 项目路径紧凑/完整 | 持久化，默认紧凑 |
| localStorage `acliv:show-session-ids` | 显示会话 ID | 持久化，默认显示 |
| localStorage `acliv:show-process-details` | 显示过程详情 | 持久化，默认隐藏 |
| localStorage `acliv:sidebar-width` | 侧栏宽度 | 持久化，默认 `288` |
| localStorage `acliv:sidebar-collapsed` | 侧栏折叠 | 持久化，默认展开 |
| localStorage `acliv:resume-terminal`、`acliv:resume-terminal:<providerId>` | 恢复终端偏好 | 持久化，默认自动默认终端 |
| `sessionStorage` `acliv:detail-scroll:<...>` | 详情滚动位置 | **不落盘**，改为进程内按会话保存（应用重启不保留，与现状一致） |
| 运行态 `hideFunctionCalls` | 隐藏工具调用 | **不持久化**，仅当前运行态（与现状一致） |

### 10.3 现有快捷键（桌面需保持）

| 快捷键 | 行为 | 位置 |
| --- | --- | --- |
| Cmd/Ctrl + `,` | 打开设置/索引弹窗（**输入框聚焦时仍生效**，判断先于输入框检查） | `App.svelte:3294` |
| Cmd/Ctrl + `/` | 折叠/展开侧栏（**输入框聚焦时仍生效**） | `App.svelte:3300` |
| Cmd/Ctrl + `K` | 打开搜索弹窗（输入框聚焦时禁用） | `App.svelte:3312` |
| `Esc` | 关闭最上层弹窗/退出搜索；输入法组合中不触发 | `App.svelte:3286-3326` |
| `j` / `k` / 方向键 | 列表页切换项目（输入框聚焦时禁用） | `App.svelte:3321-3328` |
| 输入框聚焦时 | 仅允许 Esc（关闭）及上面的 `Cmd/Ctrl+,`、`Cmd/Ctrl+/`；其余全局热键禁用 | `App.svelte:3294-3309` |
| 侧栏拖拽手柄键盘调整 | ArrowLeft/Right ±16px，Home/End 最小/最大 | `App.svelte:2437-2440` |
| 搜索弹窗 | 上下循环选择、回车打开、Esc 关闭、IME 组合期间不提交/不关闭 | `App.svelte:2608-2614` |

### 10.4 参考来源

- GPUI：<https://gpui.rs/>、<https://gpui.rs/docs/platforms/web/>、<https://gpui.rs/docs/reference/versioning/>
- GPUI Kit：<https://gpui-kit.com/docs>、<https://gpui-kit.com/docs/faq>、<https://gpui-kit.com/docs/comparison>、<https://gpui-kit.com/component/text-view>、<https://gpui-kit.com/component/message-scroller>、<https://gpui-kit.com/docs/packaging>、<https://gpui-kit.com/docs/auto-update>
- Sparkle 2（macOS 更新框架候选）：<https://sparkle-project.org/>
- Tauri v2 updater 静态清单（旧版本匹配机制）：<https://v2.tauri.app/plugin/updater/#static-json-file>
- GPUI 月度进展：<https://zed.dev/blog/this-month-in-gpui-2026-11>
- Mermaid 渲染生态：<https://crates.io/crates/gpui-kit-markdown-extras>、<https://crates.io/crates/boltz-markdown>
- 参考项目 Wake（Rust + GPUI，同类会话浏览器，MIT）：<https://github.com/iAmCorey/Wake>（`wake-core` + `wake` 工作区、`gpui` + `gpui-component`、透明标题栏与 traffic light、虚拟列表、消息渲染、主题/资源/i18n）
- Zed Markdown 渲染参考：<https://github.com/zed-industries/zed/tree/main/crates/markdown>（`parser.rs`、`mermaid.rs`、`html/html_rendering.rs`）、概览 <https://deepwiki.com/zed-industries/zed/4.7-markdown-and-rich-content-rendering>
- 仓库内：`AGENTS.md`、`src/lib/api.ts`、`src/App.svelte`、`src-tauri/src/cmd.rs`、`src-tauri/src/watcher.rs`、`src-tauri/web/src/main.rs`、`src-tauri/src/paths.rs`、`src-tauri/src/search_index/mod.rs`、`src-tauri/src/bin/search-benchmark.rs`、`deploy/Dockerfile`、`.github/workflows/release.yml`

### 10.5 构建与工具链迁移清单（Wave 1 与 M15）

引入 workspace 后以下消费者必须同步改造并验证：

| 文件/对象 | 需要处理的内容 |
| --- | --- |
| `deploy/Dockerfile` | workspace 构建上下文、`Cargo.toml`/`Cargo.lock` 位置、依赖缓存层、`acliv-web` 产物路径（当前写死 `src-tauri/web/...`、`src-tauri/web/target/release/acliv-web`） |
| `.github/workflows/ci.yml` | 路径过滤、Cargo 缓存、检查命令（核心/桌面/Web 分开） |
| `.github/workflows/docker-release.yml` | 共享核心 crate 变更也触发 Web Docker 构建 |
| `.github/workflows/release.yml` | workspace 产物路径；`latest.json` 冻结在最后 Tauri 版本；新增 GPUI macOS 发布 job 与独立更新源 |
| `scripts/sync-version.*` | workspace member 版本同步 |
| `scripts/assert-version.sh` | 新的 manifest 与 lockfile 版本检查 |
| `scripts/check.sh` / `check.ps1` | 核心、桌面（macOS/Windows）、Web 分别检查 |
| `src-tauri/src/bin/search-benchmark.rs` | 去掉 `#[path]`，改为依赖 `acliv-core`（可用 `--features desktop` 或 moved service） |
| npm / Vite / `src/` | 保持 Web 前端构建；Wave 7 清理 `@tauri-apps/*` 与 Tauri 构建脚本引用 |

## 11. 跨模块前置检查（Wave 门禁）

各模块的「前置/待补齐」已写入 §5 对应模块（M0–M15）；这里只保留跨模块阶段门禁与硬约束。

- **产品范围、用户体验与功能取舍已冻结**（bundle identifier 沿用 `com.aicli.historyviewer`，见 D18）；技术实现仍有 §9.3 列出的 Wave 0 待验证项。

### 11.1 阶段门禁

| 阶段 | 负责模块 | 门禁项（详见各模块「前置/待补齐」） |
| --- | --- | --- |
| Wave 0 | M0、M1、M6、M7、M11、M13、M14 | 依赖版本锁定与工具链；Markdown/Mermaid 夹具；中文 IME 与字体；标题栏/窗口验证；目录选择/剪贴板/终端验证；可安装的 macOS arm64 `.app`+DMG（签名/公证口径见 §6.8）；**Wave 0 纵向原型（§6.1）**；**GPUI 更新机制评估（Sparkle 2/自研）与失败恢复**；**数据隔离（`ACLIV_APP_DATA_DIR`）验证**；性能基线（D13）；可访问性基线 |
| Wave 1–2 前 | M0、M1、M2、M3、M4、M5、M6、M8、M9、M10、M15 | 核心边界用例与 desktop feature 边界；**Dockerfile/CI/版本脚本/benchmark 适配（§10.5）**；设计 token、字体映射、资源图标、i18n 规范；状态与异步模型（§3.1）；`ui-state.json` schema；平台菜单与焦点；Markdown 图片；错误/空态/加载态清单；清理边界用例 |
| Wave 5–7 前 | M11、M12、M13、M14、M15 | 可访问性收尾清单（D10，最后阶段执行）；更新后端与 UI 接口；macOS 发布细节；更新机制定案（Sparkle 2/自研）与失败恢复；旧 Tauri 更新源冻结与发布说明；CI/发布脚本/文档；许可合规；验收清单 |

### 11.2 跨模块硬约束

- **异步与并发**：列表/详情/搜索/索引的请求使用可取消 task 模型并丢弃过期结果，但必须配合并发上限/优先级（取消不能中断已开始的同步 Rust 函数）；SQLite、Markdown/Mermaid 解析与渲染在后台 executor 执行，不阻塞 UI 帧（§3.1，M0/M4/M5/M6/M7/M8/M9）。
- **数据与配置**：保留与框架无关的 `acliv/config.json`（provider overrides）、`acliv/search-index/search.db`、会话源文件；新增 `ui-state.json`；并行开发/测试必须使用 `ACLIV_APP_DATA_DIR` 隔离（§3.2）；旧 Tauri WebView 数据不保留、不做历史兼容/回滚（M0.5/M14，D7）。
- **并行版本**：GPUI 开发/测试禁止写正式数据目录；破坏性测试只用 fixture 副本；GPUI 增加进程级单实例锁；发布要求先卸载旧 Tauri（§3.2）。
- **平台范围**：macOS 15 Sequoia+（Apple Silicon arm64）发布；Windows x64 功能开发构建、不打包不发布；Linux 仅 Web/Docker（D3）。
- **功能完整性**：两端不删减、不简化现有功能；不可实现项按 §1.2 处理（D17）。
- **Web 边界**：Svelte 仅服务 Web 端，保持现有功能；Wave 1 只改构建路径（Docker/CI），Wave 7 清理 Tauri 依赖与桌面分支（D4/D5）。
- **可访问性**：键盘路径全程保留；AccessKit 标注补齐与 VoiceOver/Narrator 抽验在 Wave 7 收尾执行，未通过不进稳定版（D10）。
