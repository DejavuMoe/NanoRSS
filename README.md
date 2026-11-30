# NanoRSS

极其小巧、安全、快速的个人自托管 RSS 阅读器。单容器、单二进制、只依赖 SQLite。

> 状态：v0.1.0 开发中，尚未发布正式版本（目前只有 `edge` 镜像）。设计见 [`docs/design.md`](docs/design.md)，调研见 [`docs/research/`](docs/research/)。

## 特性

- **单用户、零外部依赖**：SQLite（WAL），静态 musl 二进制，distroless 镜像（压缩后 ≤ 12 MiB，空闲内存 ≤ 25 MiB）。
- **安全抓取**：所有出站请求经过同一个 `safehttp`——连接时校验 IP（防 SSRF / DNS rebinding）、重定向逐跳复检、体积与超时上限；Feed HTML 用 allowlist 严格清洗，页面启用严格 CSP。
- **命名代理**：HTTP / HTTPS / SOCKS5 / SOCKS5h，全局默认 + 每个订阅单独选择；代理不可用时抓取直接失败，**绝不回退直连**。
- **GitHub 仓库源**：输入 `owner/repo` 即可订阅 Releases / Commits / Tags；可选一个只读 Token，用于回填历史和同步仓库改名。
- **公开页面**：挑选订阅或文件夹，在 `/p/<地址>` 发布只读网页（零 JavaScript）与 RSS / Atom / JSON Feed / OPML；不会暴露阅读状态、内部 ID 或（默认）订阅地址。
- 简体中文 / English 界面（默认跟随浏览器）、文件夹、OPML 导入导出、命令面板（`Ctrl/⌘+K`）、键盘快捷键、暗色模式、移动端单栏布局。

## 快速开始

```bash
curl -fsSLO https://raw.githubusercontent.com/DejavuMoe/NanoRSS/master/compose.yaml
docker compose up -d
docker compose logs nanorss    # 首次启动会打印一次性 setup token
```

打开 `http://localhost:8080`，用日志里的 setup token 创建账户。

正式部署时：

1. 在前面放一个 TLS 反向代理（Caddy / nginx / Traefik），并把 `NANORSS_BASE_URL` 设为外部的 `https://` 地址。HTTPS 下会话 cookie 才会带 `Secure` 并使用 `__Host-` 前缀。
2. 反代会设置 `X-Forwarded-For` 时，把反代所在网段写进 `NANORSS_TRUSTED_PROXIES`，登录限速和公开页限流才能拿到真实客户端 IP。
3. 建议把密钥加密密钥（KEK）放在数据卷之外：`openssl rand -out secrets/nanorss_kek 32`，再按 `compose.yaml` 里的注释启用 `secrets`。不设置时首次启动会在 `/data/kek` 自动生成并在状态页告警——此时备份数据卷就等于备份了密钥。
4. 生产环境建议固定正式版本（`ghcr.io/dejavumoe/nanorss:v0.1.0`）或 digest（`…@sha256:…`），不要跟随 `edge`。

数据卷 `/data` 必须位于本地文件系统（SQLite WAL 不支持 NFS / SMB）。

### 镜像

`ghcr.io/dejavumoe/nanorss`，linux/amd64 与 linux/arm64，附带 SBOM 和 provenance 证明。

| 标签 | 含义 |
|---|---|
| `latest` | 最新正式版本 |
| `vX.Y.Z` | 指定正式版本（如 `v0.1.0`） |
| `edge` | `master` 最新通过 CI 的构建，用于尝鲜和测试 |

容器以 65532 用户运行，只读根文件系统、去掉全部 capabilities、`no-new-privileges`；健康检查使用内置的 `nanorss healthcheck`，不依赖 shell。

## 配置

环境变量（均以 `NANORSS_` 开头）：

| 变量 | 默认 | 说明 |
|---|---|---|
| `BASE_URL` | `http://localhost:8080` | 外部访问地址，用于 Origin 校验、公开 Feed 的绝对链接和 cookie 策略 |
| `LISTEN` | `0.0.0.0:8080` | 监听地址 |
| `DATA_DIR` | `/data` | 数据目录 |
| `KEK_FILE` | `/run/secrets/nanorss_kek` | 32 字节 KEK（原始字节或 base64） |
| `TRUSTED_PROXIES` | 空 | 可信反向代理 CIDR，逗号分隔 |
| `FETCH_CONCURRENCY` / `FETCH_PER_HOST` | `8` / `2` | 全局 / 单主机抓取并发 |
| `FETCH_TIMEOUT` | `20s` | 单次请求超时 |
| `FETCH_MAX_BODY` | `15MiB` | 解压后响应体上限 |
| `FETCH_ALLOW_CIDRS` | 空 | 允许抓取的私网网段（默认拒绝所有私网目标） |
| `FETCH_ALLOW_PORTS` | 空 | 80/443 之外允许的目标端口 |
| `LOG` / `LOG_FORMAT` | `info` / `text` | 日志过滤与格式（`text` / `json`） |

其余设置（默认代理、轮询间隔、保留天数、快捷键等）在网页的“设置 → 通用”中修改。

## 代理：搭配 warpsocks

[warpsocks](https://github.com/DejavuMoe/warpsocks) 把 Cloudflare WARP 暴露成 SOCKS5，适合给抓取换一个出口。

1. 在 `compose.yaml` 中取消 `warpsocks` 服务的注释，修改 `SOCKS_PASS`，并给 `nanorss` 加上 `depends_on: [warpsocks]`。sidecar 不需要映射到宿主机端口，NanoRSS 通过 compose 网络访问它。
2. `docker compose up -d`。
3. 在 NanoRSS 的“设置 → 代理”中添加：协议 `socks5h`、主机 `warpsocks`、端口 `1080`，填上相同的用户名和密码，点“测试”。
4. 在“设置 → 通用”中设为默认代理，或者只给个别订阅指定。

推荐 `socks5h`：域名由代理端（经 WARP）解析。注意 WARP 出口访问不到你的内网，内网 Feed 请为该订阅选择“直连”。

## GitHub 仓库

“设置 → GitHub”中输入 `owner/repo` 或仓库 URL，勾选 Releases / Commits / Tags。

- **不配置 Token**：只用 GitHub 公开的 Atom 地址（每个子源最近约 10 条），不消耗 API 额度。
- **配置 Token**：添加时额外回填更早的 Releases（30 条）和 Commits（50 条），并每天同步仓库改名、默认分支变更；仓库变为私有时自动从公开页面中移除。

Token 建议使用 fine-grained personal access token：Repository access 选 “Public repositories (read-only)”，不授予任何额外权限。Token 加密存储，只会发送给 `api.github.com`。

## 公开页面

在“设置 → 公开页面”中填写标题，选择要公开的订阅或文件夹（文件夹以后新增的订阅会自动包含），打开“发布”并保存后即可访问：

| 地址 | 内容 |
|---|---|
| `/p/<地址>` | 网页（零 JavaScript，分页） |
| `/p/<地址>/feed.xml` | RSS 2.0 |
| `/p/<地址>/feed.atom` | Atom 1.0 |
| `/p/<地址>/feed.json` | JSON Feed 1.1 |
| `/p/<地址>/subscriptions.opml` | OPML（需单独开启，会公开成员订阅地址） |

默认：随机地址（可自定义或一键更换使旧链接失效）、只显示摘要、隐藏来源地址、`noindex`。网页的界面文字按访客浏览器语言显示中文或英文。未发布或不存在的页面一律返回 404；每个 IP 每分钟限 120 次请求。

## 备份

“设置 → 通用 → 系统状态”中的“立即备份”会在数据目录生成一致的 SQLite 快照。备份时请同时保存 KEK（`NANORSS_KEK_FILE` 或 `/data/kek`），否则加密存储的 GitHub Token、代理密码无法解开。

## 开发

工具链统一由 [mise](https://mise.jdx.dev) 管理（`mise.toml`）。Rust 构建与测试在 Linux 中进行；日常以 GitHub Actions 为准（格式、clippy、测试、规模预算、cargo-deny、双架构构建、镜像预算与加固冒烟测试并行运行）。

```bash
mise install          # 安装 rust / node / pnpm（Linux 上另含 zig、cargo-zigbuild）
mise run web-build    # 构建前端到 web/dist
mise run test         # Rust 测试
mise run lint         # rustfmt + clippy + svelte-check
mise run dev-server   # 后端 :8080
mise run dev-web      # 前端 Vite dev server（代理 /api 到 :8080）
mise run docker       # 构建镜像
```

技术栈：Rust（axum · rusqlite · reqwest · ammonia · feed-rs）+ Svelte 5 SPA（Vite · TypeScript）。参与开发前请阅读 [`AGENTS.md`](AGENTS.md)。

## 许可证

[Apache-2.0](LICENSE)
