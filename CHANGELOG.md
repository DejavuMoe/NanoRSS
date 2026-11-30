# Changelog / 更新日志

All notable changes are recorded here, in English and Chinese. Versions follow [Semantic Versioning](https://semver.org/); release tags are `vX.Y.Z`.

所有重要变更都记录在这里，中英文对照。版本号遵循[语义化版本](https://semver.org/lang/zh-CN/)，发布 tag 为 `vX.Y.Z`。

## [Unreleased]

### English

**Fixed**
- GitHub repository **Tags** sources could not be subscribed: GitHub's `tags.atom` has an empty `<content>` in every entry, which the parser rejected as "missing text". Empty Atom text elements (including empty CDATA) are now ignored instead. Feeds that parse cleanly are left untouched, and the clean-up runs in linear time.
- Many feeds on one host (for example GitHub) no longer stall fetching for every other host.
- Feeds whose entries carry no dates are no longer polled every 5 minutes; adaptive polling never drops below 5 minutes.
- A feed whose fetch crashed is no longer stuck until the next restart.

**Security**
- A proxy's own host name, which skips the private-address check so a sidecar proxy works, can no longer be used as a feed URL or redirect target through that proxy.

### 中文

**修复**
- 无法订阅 GitHub 仓库的 **Tags**：GitHub 的 `tags.atom` 每个条目都带一个空的 `<content>`，解析器会以 “missing text” 拒绝整个文档。现在会忽略空的 Atom 文本元素（包括空 CDATA）；能正常解析的 feed 不做任何改动，清理过程为线性时间。
- 同一主机（例如 GitHub）的大量订阅不再拖慢其他主机的抓取。
- 条目没有日期的订阅不再每 5 分钟抓取一次；自适应间隔不会低于 5 分钟。
- 抓取过程崩溃的订阅不再卡住直到重启。

**安全**
- 代理自身的主机名会跳过私网地址检查（以便使用 sidecar 代理），现在不能再经该代理作为订阅地址或重定向目标被抓取。

## [0.1.0] - 2026-12-01

First public release. / 首个正式版本。

### English

**Reading**
- Three-pane reader (sidebar, list, article) that becomes a drawer and single pane on phones; unread / all / starred views, folders and per-feed views.
- Mark as read on open (optional), star, mark all read with confirmation, focus mode, previous/next pager at the end of an article.
- Keyboard shortcuts (`j/k`, `n/p`, `o`, `v`, `m`, `s`, `f`, `Shift+A`, `r`, `g u/a/s`, `?`) and a command palette (`Ctrl/⌘+K`).
- Chinese and English interface, following the browser by default; light, dark and system themes.

**Feeds**
- Add a feed, a website (feed discovery) or a GitHub repository (Releases / Commits / Tags) from one dialog.
- Adaptive polling (5 min to 24 h) with conditional requests, `Retry-After`, exponential back-off and automatic pausing of feeds broken for a week.
- OPML import and export; folders.
- Named proxies (HTTP, HTTPS, SOCKS5, SOCKS5h) with a global default and per-feed choice; fail-closed, never a direct fallback. Works with the [warpsocks](https://github.com/DejavuMoe/warpsocks) sidecar.
- Optional read-only GitHub token for backfill and rename sync; private repositories are never published.

**Public page**
- Publish chosen feeds or folders at `/p/<slug>` as a zero-JavaScript page plus RSS 2.0, Atom 1.0, JSON Feed 1.1 and optional OPML.
- Hides read state, internal IDs and (by default) source URLs; `noindex` by default; ETag caching; 120 requests per minute per IP; page chrome follows `Accept-Language`.

**Security**
- `safehttp`: one outbound client that checks every resolved IP (SSRF and DNS rebinding), re-validates every redirect hop and caps size and time.
- Feed HTML sanitised with ammonia before storage; strict CSP; Argon2id passwords; CSRF protection; login throttling; secrets encrypted at rest with a separate key-encryption key.
- Container runs as UID 65532 on a read-only root filesystem with no capabilities.

**Delivery**
- Static musl binary for amd64 and arm64, distroless image on GHCR with SBOM and provenance; release binaries with SHA-256 checksums.
- CI budgets: image ≤ 12 MiB gzip, idle RSS ≤ 25 MiB, cold start ≤ 300 ms, frontend ≤ 85 KiB gzip, timeline p95 < 50 ms at 500 feeds / 500k entries.

### 中文

**阅读**
- 三栏阅读器（侧栏、列表、正文），手机上变为抽屉和单栏；未读 / 全部 / 星标视图，按文件夹和订阅浏览。
- 打开即标为已读（可关闭）、星标、二次确认的全部标为已读、专注阅读、文章末尾的上一篇 / 下一篇。
- 键盘快捷键（`j/k`、`n/p`、`o`、`v`、`m`、`s`、`f`、`Shift+A`、`r`、`g u/a/s`、`?`）和命令面板（`Ctrl/⌘+K`）。
- 简体中文 / English 界面，默认跟随浏览器；浅色、深色、跟随系统三种主题。

**订阅**
- 在同一个对话框里添加 Feed、网站（自动发现订阅源）或 GitHub 仓库（Releases / Commits / Tags）。
- 自适应抓取间隔（5 分钟到 24 小时），支持条件请求、`Retry-After`、指数退避，持续失败一周的订阅自动暂停。
- OPML 导入导出；文件夹。
- 命名代理（HTTP、HTTPS、SOCKS5、SOCKS5h），全局默认加每个订阅单独选择；代理失败即失败，绝不回退直连。可搭配 [warpsocks](https://github.com/DejavuMoe/warpsocks) sidecar 使用。
- 可选只读 GitHub Token，用于回填历史和同步改名；私有仓库永远不会被公开。

**公开页面**
- 把选中的订阅或文件夹发布到 `/p/<地址>`：零 JavaScript 网页，以及 RSS 2.0、Atom 1.0、JSON Feed 1.1 和可选的 OPML。
- 不暴露阅读状态、内部 ID 和（默认）来源地址；默认 `noindex`；ETag 缓存；每 IP 每分钟 120 次；页面文字按 `Accept-Language` 显示中文或英文。

**安全**
- `safehttp`：唯一的出站客户端，校验每个解析出的 IP（防 SSRF 和 DNS rebinding），逐跳复检重定向，限制体积和时间。
- Feed HTML 入库前经 ammonia 清洗；严格 CSP；Argon2id 密码；CSRF 防护；登录限速；机密字段用独立的密钥加密密钥加密存储。
- 容器以 65532 用户运行，只读根文件系统，无任何 capability。

**交付**
- amd64 / arm64 静态 musl 二进制，GHCR 上的 distroless 镜像附带 SBOM 和 provenance；Release 附带二进制和 SHA-256 校验和。
- CI 预算：镜像 ≤ 12 MiB（gzip）、空闲内存 ≤ 25 MiB、冷启动 ≤ 300 ms、前端 ≤ 85 KiB（gzip）、500 订阅 / 50 万条目下时间线 p95 < 50 ms。

[Unreleased]: https://github.com/DejavuMoe/NanoRSS/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/DejavuMoe/NanoRSS/releases/tag/v0.1.0
