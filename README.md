# acliv

acliv 是一个 AI CLI 会话历史查看器，帮助你在一个界面中浏览、搜索和继续不同 AI 编程工具产生的本地会话。

支持 Windows、macOS 桌面端，以及适合 Linux 服务器部署的 Web 模式。

## 功能

| 总结 | 功能 |
| --- | --- |
| 多 provider | 统一浏览 Claude Code、Codex、Gemini、OpenClaw、OpenCode、Pi、omp、DSH和 Hermes Agent 会话 |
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

## 本地开发

环境要求：Node.js 18+、Rust stable。

```bash
npm install
npm exec tauri dev
```

macOS 和 Windows 的桌面版统一使用 `src-tauri/icons` 下的图标资源，开发版与
Release 版保持相同的应用名称和图标。macOS 正式版打包不再额外生成分层图标资源。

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

用 `docker logs -f acliv` 查看日志，`docker restart acliv` 重启。升级保留密码、配置和数据卷。详见 [Web 部署与管理](docs/extensions/linux-deploy-optimization-plan.md)。

## 项目结构

```text
.
├── assets/screenshots/       # README 截图
├── deploy/                   # Docker 与 Linux 部署
├── docs/                     # 分类文档与发布说明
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

文档分类和索引见 [docs/readme.md](docs/readme.md)。

## License

MIT

Hermes Agent 的浅色和深色图标来自 [Wake](https://github.com/iAmCorey/Wake)，© 2026 Corey Chiu，使用 [MIT 许可证](https://github.com/iAmCorey/Wake/blob/main/LICENSE)。
