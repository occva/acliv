# Linux Web 部署与管理

## 安装和升级

在已安装 Docker 的 Linux 服务器上运行以下命令。每次升级也运行同一条命令。

```bash
curl -fsSL https://raw.githubusercontent.com/occva/acliv/master/deploy/install.sh | sudo bash
```

脚本用 `docker run` 启动一个名为 `acliv` 的容器。默认拉取最新正式版，监听 `0.0.0.0:17860`。在防火墙和安全组允许此端口后即可访问 `http://服务器IP:17860`。内置 Web 服务使用明文 HTTP，登录验证无法加密传输内容。

默认用户名为 `admin`。可在服务器上查看随机生成的登录密码。

```bash
sudo grep '^ACLIV_WEB_PASSWORD=' /opt/acliv/deploy/.env
```

默认配置文件为 `/opt/acliv/deploy/.env`，权限为 `600`，包含密码、API 令牌和挂载配置。非 root 安装使用 `~/acliv/deploy/.env`。升级时请使用相同的用户和安装目录。脚本先拉取镜像，新容器启动并通过检查后再删除旧容器。启动失败时恢复旧容器。数据卷不会回滚，升级前请备份。

## 日常操作

```bash
docker logs -f acliv
docker restart acliv
docker stop acliv
docker start acliv
docker rm -f acliv  # 删除容器，保留配置和 acliv_app_data 数据卷
```

## 可选设置

按需替换安装命令末尾的 `sudo bash`。也可以在源码目录直接运行 `sudo bash deploy/install.sh`。

| 目的 | 命令结尾 |
| --- | --- |
| 只允许本机访问 | `sudo env BIND_HOST=127.0.0.1 bash` |
| 更改端口 | `sudo env ACLIV_PORT=17861 bash` |
| 允许官方 Skill 通过可信内网 HTTP 连接 | `sudo env ACLIV_WEB_SKILL_ALLOW_HTTP=1 bash` |
| 跟随 master | `sudo env ACLIV_VERSION=latest bash` |
| 恢复正式版渠道 | `sudo env ACLIV_VERSION=stable bash` |
| 本次指定版本 | `sudo env ACLIV_VERSION=1.0.20 bash` |
| 指定会话所属用户 | `sudo env ACLIV_HOST_HOME=/home/alice bash` |

`ACLIV_WEB_SKILL_ALLOW_HTTP` 默认为 `0`，官方 Skill 只允许 HTTPS 和本机回环 HTTP。需要远程 HTTP 时，在服务端 `.env` 中设为 `1`，重新运行安装命令重建容器，再给 Agent 配置 `ACLIV_BASE_URL=http://服务器IP:17860`。修改 `.env` 后只执行 `docker restart` 不会重新加载配置。服务器和 Skill 都需要更新到支持此开关的版本。

该开关由官方 Skill 在登录前检查，不改变浏览器访问方式或 Web 监听端口。HTTP 下密码和历史内容可被截获，服务端返回的配置也可被篡改。仅在可信网络中开启，公网请使用 HTTPS 或可信隧道。

首次安装时，脚本在调用 sudo 的用户或当前用户的主目录中查找会话。支持 Claude、Codex、Gemini、OpenClaw、OpenCode、Pi、OMP、DSH 和 Hermes Agent。脚本只读挂载会话目录及对应的归档、索引和数据库文件。要自定义路径，可在 `.env` 中填写工具根目录，例如 `CODEX_DIR=/home/alice/.codex`。留空表示自动查找，设为 `off` 可停用。修改后重新运行安装命令。

Hermes Agent 默认查找 `~/.hermes`，也可指定 `HERMES_DIR=/home/alice/.hermes` 或单个档案目录。安装器只读挂载主目录和 `profiles/*` 下的 `state.db` 及已有的 `-wal`、`-shm` 文件。新增档案或数据库文件被替换后，重新运行安装命令更新挂载。

旧版单服务部署可复用原配置目录和具名数据卷。使用自定义覆盖配置的实例需先核对端口、网络和挂载，脚本不会自动替换这些实例。
