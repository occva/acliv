# ACLIV

ACLIV 是一个 AI CLI 会话历史查看器，帮助你在一个界面中浏览、搜索和继续不同 AI 编程工具产生的本地会话。

支持 Windows、macOS 桌面端，以及适合 Linux 服务器部署的 Web 模式。

## 功能

- 统一浏览 Claude、Codex、Gemini、OpenClaw、OpenCode、Pi、OMP、DSH 和 Hermes Agent 会话
- 按项目和 Provider 分类，按最近活跃时间排序
- 全文搜索历史消息，并快速跳转到匹配位置
- 展示 Markdown、代码块、Mermaid、thinking 和工具调用过程
- 支持 fork、分支和子代理会话
- 支持会话恢复命令、路径复制和安全删除
- 支持暗色与亮色主题

## Screenshots

| Main Overview | Search Dialog |
| :-----------: | :-----------: |
| ![Main Overview](assets/screenshots/overview.png) | ![Search Dialog](assets/screenshots/search-dialog.png) |

| Search Index Panel | Session Detail |
| :----------------: | :------------: |
| ![Search Index Panel](assets/screenshots/index-panel.png) | ![Session Detail](assets/screenshots/session-detail.png) |

## 下载

桌面安装包可从 [GitHub Releases](https://github.com/occva/acliv/releases/latest) 下载。

## 本地开发

环境要求：Node.js 18+、Rust stable。

```bash
npm install
npm exec tauri dev
```

macOS 正式版打包需要 Xcode 26 或更新版本。打包前会自动将
`src-tauri/icons/AppIcon.icon` 编译为 `Assets.car`，并通过 `CFBundleIconName`
使用系统分层图标，避免旧位图在新版 macOS 中被缩小并套上灰色底板。
旧版 macOS 继续使用 `icon.icns`，Windows 图标不受影响。仅编译图标资源可运行：

```bash
bash scripts/prepare-macos-icon.sh
```

启动 Web 模式：

```bash
npm run web:start
```

默认访问地址为 `http://127.0.0.1:17860`。

Hermes Agent 默认读取 `~/.hermes/state.db` 和 `profiles/*/state.db`，也支持 `HERMES_HOME`。可在设置中选择 Hermes 主目录、单个档案目录或 `state.db` 文件。会话只读，复制的恢复命令包含对应的 `--profile`。

## Linux 部署

```bash
curl -fsSL https://raw.githubusercontent.com/occva/acliv/master/deploy/install.sh | sudo bash
```

安装和升级都运行上面这条命令。脚本用 `docker run` 启动一个名为 `acliv` 的容器，默认使用最新正式版。打开 `http://服务器IP:17860`，用户名为 `admin`。在服务器上查看随机密码：

```bash
sudo grep '^ACLIV_WEB_PASSWORD=' /opt/acliv/deploy/.env
```

服务直接监听 `17860`，登录和会话内容通过明文 HTTP 传输。

用 `docker logs -f acliv` 查看日志，`docker restart acliv` 重启。升级保留密码、配置和数据卷。详见 [Web 部署与管理](docs/LINUX_DEPLOY_OPTIMIZATION_PLAN.md)。

## 项目结构

```text
.
├── assets/screenshots/       # README 截图
├── deploy/                   # Docker 与 Linux 部署
├── docs/                     # 设计文档与发布说明
├── public/                   # 图标与全局样式
├── scripts/                  # 检查、构建与发布脚本
├── src/                      # Svelte 前端
├── src-tauri/
│   ├── src/
│   │   ├── session_manager/  # Provider 会话解析
│   │   └── search_index/     # 搜索索引
│   └── web/                  # 独立 Web 服务
└── .github/workflows/        # CI 与发布工作流
```

## License

MIT

Hermes Agent 的浅色和深色图标来自 [Wake](https://github.com/iAmCorey/Wake)，© 2026 Corey Chiu，使用 [MIT 许可证](https://github.com/iAmCorey/Wake/blob/main/LICENSE)。
