# acliv

acliv 是一个 AI CLI 会话历史查看器，帮助你在一个界面中浏览、搜索和继续不同 AI 编程工具产生的本地会话。


## 功能

| 总结 | 功能 |
| --- | --- |
| 多 provider | 统一浏览 Claude Code、Codex、Gemini、OpenClaw、OpenCode、Pi、omp、DSH、Hermes Agent 和 ZCode 会话 |
| 分类浏览 | 按项目和 Provider 分类，按最近活跃时间排序，支持 fork、分支和子代理会话 |
| 全文搜索 | 搜索历史消息，支持相关度/最近排序、项目与时间范围筛选，以及命中片段跳转 |
| 会话内容 | 展示 Markdown、代码块、Mermaid、thinking 和工具调用过程，可切换只看最终回答 |
| 会话操作 | 支持复制恢复命令、在桌面终端继续会话、打开项目目录，以及安全删除会话 |
| 历史清理 | 按最后活动时间、来源和项目筛选旧对话，仅清理 ACLIV，或确认后同时删除核验过的本地会话文件 |
| 自动索引 | 自动监听会话变更并增量更新搜索索引，支持手动同步或重建索引 |

## Screenshots
![Main Overview](assets/screenshots/overview.png) 


## 下载

桌面安装包可从 [GitHub Releases](https://github.com/occva/acliv/releases/latest) 下载。

## AI 接入

**macOS 桌面端** 在「设置 → AI 接入」中选择「复制配置」，把 `acliv` 条目合并到 AI 工具的 `mcpServers`，重新连接后调用 `get_stats`。配置包含应用路径和访问密钥 `ACLIV_MCP_TOKEN`，请妥善保存。多个工具可共用同一份配置。确认重置密钥后，旧配置立即失效。关闭「需要访问密钥」后可复制免认证配置，本机同一用户的工具均可读取会话索引。

**Web / Docker** 将 [acliv Skill 目录](assets/skills/acliv/) 整体复制到 Agent 的 Skill 目录。为 Agent 配置 `ACLIV_BASE_URL` 和服务启动时 `.env` 中的 `ACLIV_WEB_PASSWORD`，无需另外获取 Token。远程连接默认使用 HTTPS。服务端须启用认证并支持 `readOnly` 登录。Skill 使用的会话只允许查询，密码本身仍可登录管理界面，只交给可信的 Agent。

仅在可信内网需要远程 HTTP 时，在服务端 `/opt/acliv/deploy/.env` 设置 `ACLIV_WEB_SKILL_ALLOW_HTTP=1`，重新运行安装命令使配置生效，并为 Agent 明确指定 `http://` 地址。设为 `0` 恢复默认限制。本机回环地址始终允许 HTTP。此开关只影响官方 Skill，HTTP 会明文传输密码和会话内容。

两端可搜索、列出项目和会话、读取消息、查询统计。桌面 MCP 通过 stdio 运行，关闭窗口后仍能查询已建索引。打开桌面应用可同步新消息。详见 [接入与配置](docs/extensions/cli-mcp.md)。

AI 客户端可能把历史内容发送给云端模型。只读权限允许读取对话正文，自动遮盖也可能遗漏密钥，尤其是桌面搜索片段截掉了字段名时。仅连接你信任其读取完整历史的客户端。

## 本地开发

环境要求：Node.js 18+、Rust stable。

桌面端（根目录 Cargo 包）：

```bash
./scripts/run-dev-macos.sh   # macOS：构建并打开 ACLIV.app（推荐）
cargo run                    # 直接运行裸二进制
```


Web 前端/后端：

```bash
cd web/frontend
npm ci
cd ../..
npm --prefix web/frontend run build
cargo run -p acliv-web
```
构建可发布的 macOS `.app`/DMG、更新包和 `acliv-update.json`：

```bash
./scripts/build-release-macos.sh --version 1.0.30 --notes-file docs/releases/v1.0.30.md
```

发布流水线为 `.github/workflows/release.yml`（macOS 桌面）和 `.github/workflows/docker-release.yml`（GHCR Web 镜像）。成熟版本在 `master` 上提交版本号和发布说明后，执行 `./scripts/publish-release.sh --version <x.y.z>` 推送提交与 `v<x.y.z>` 标签，由 Actions 生成桌面发布并推送版本镜像。历史镜像补发可在 Docker Release 工作流中通过 `version` 输入触发。

仅启动前端的开发服务器：`cd web/frontend && npm run dev`。Web 服务默认访问地址为 `http://127.0.0.1:17860`。

## Linux 部署

```bash
curl -fsSL https://raw.githubusercontent.com/occva/acliv/master/deploy/install.sh | sudo bash
```

安装和升级都运行上面这条命令。脚本用 `docker run` 启动一个名为 `acliv` 的容器，默认使用最新正式版。打开 `http://服务器IP:17860`，用户名为 `admin`。在服务器上查看随机密码：

```bash
sudo grep '^ACLIV_WEB_PASSWORD=' /opt/acliv/deploy/.env
```

服务直接监听 `17860`，登录和会话内容通过明文 HTTP 传输。

用 `docker logs -f acliv` 查看日志，`docker restart acliv` 重启。升级保留密码、配置和数据卷。详见 [Web 部署与管理](docs/extensions/linux-deploy-optimization-plan.md)。

## 项目结构

```text
.
├── Cargo.toml                # 根桌面包 acliv-desktop + Cargo workspace
├── src/                      # GPUI 桌面端：app / ui / services / theme / config
├── resources/                # 桌面图标与更新公钥
├── web/
│   ├── frontend/             # Svelte Web 前端（package.json / src / public / Vite）
│   └── backend/              # Axum Web 服务（REST / 鉴权）
├── crates/
│   ├── acliv-core/src/       # 共享核心：session_manager / search_index / paths
│   │                         # （desktop feature：terminal / watcher）
│   └── acliv-release-tool/   # macOS 更新包 minisign 签名工具
├── assets/screenshots/       # README 截图
├── deploy/                   # Docker 与 Linux 部署（保留现有 install.sh URL）
├── docs/                     # 分类文档与发布说明
├── scripts/                  # 检查、版本、发布脚本
└── .github/workflows/        # CI 与 GPUI macOS 发布流水线
 ```

文档分类和索引见 [docs/readme.md](docs/readme.md)。

## 致谢

部分实现借鉴了 [Wake](https://github.com/iAmCorey/Wake)。

## License

MIT
