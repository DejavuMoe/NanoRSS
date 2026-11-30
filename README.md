# NanoRSS

极其小巧、安全、快速的个人自托管 RSS 阅读器。单容器、单二进制、只依赖 SQLite。

> 状态：开发中（v0.1 / M0 骨架）。设计见 [`docs/design.md`](docs/design.md)，调研见 [`docs/research/`](docs/research/)。

## 特性（v0.1 目标）

- 单用户，SQLite（WAL），零外部依赖
- 安全抓取：SSRF 连接时校验、体积/时间上限、严格 HTML 清洗与 CSP
- 命名代理：HTTP / HTTPS / SOCKS5 / SOCKS5h，全局默认 + 每 Feed 选择
- GitHub 仓库源：releases / commits / tags，可选单个只读 Token
- 公开集合：多选 Feed / 文件夹，输出 HTML、RSS、Atom、JSON Feed、OPML
- 文件夹分类、OPML 导入导出、快捷键、暗色模式

## 技术栈

Rust（axum · rusqlite · reqwest · ammonia · feed-rs · askama）+ Svelte 5 SPA（Vite · TypeScript）。
运行镜像：`gcr.io/distroless/static-debian13:nonroot`。

## 开发

工具链统一由 [mise](https://mise.jdx.dev) 管理（`mise.toml`）。Rust 构建与测试在 Linux（WSL）中进行。

```bash
mise install          # 安装 rust / node / pnpm（Linux 上另含 zig、cargo-zigbuild）
mise run web-build    # 构建前端到 web/dist
mise run test         # Rust 测试
mise run lint         # rustfmt + clippy + svelte-check
mise run dev-server   # 后端 :8080
mise run dev-web      # 前端 Vite dev server（代理 /api 到 :8080）
mise run docker       # 构建镜像
```

## 部署

```bash
docker compose up -d --build
docker compose logs nanorss   # 首次启动的 setup token 会打印在日志中（M3 起）
```

数据卷 `/data` 必须位于本地文件系统（SQLite WAL 不支持 NFS/SMB）。

## 许可证

[Apache-2.0](LICENSE)
