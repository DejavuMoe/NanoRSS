# NanoRSS 调研综合结论与设计建议

> 日期：2026-11-30
> 输入：5 份 Codex 子代理调研报告（同目录 01–05）+ 主控对关键事实的一手核实。
> 状态：**建议稿**，待决问题见末尾，拍板后再进入正式设计文档。

## 0. 已人工核实的关键事实

| 事实 | 来源 | 结论 |
|---|---|---|
| 同一 GitHub 用户的所有 PAT 共享 5,000 req/h | docs.github.com REST rate limits | ✅ 多 token 不叠加额度 |
| ToS H："You may not share API tokens to exceed GitHub's rate limitations." | GitHub ToS | ✅ |
| ToS B.3："One person or legal entity may maintain no more than one free Account" | GitHub ToS | ✅ |
| 带 Authorization 的条件请求返回 304 不计主限额 | GitHub REST best practices | ✅ |
| Go `net/http`：`"socks5" is treated the same as "socks5h"`（远程 DNS） | golang/go transport.go | ✅ |
| Miniflux 仅支持 PostgreSQL ≥ 11 | miniflux.app/docs/requirements | ✅ |
| Miniflux 2.3.4 修复 per-feed proxy 绕过私网限制 | miniflux release 2.3.4 | ✅（报告中的 CVE 编号未能核实，以 release note 为准） |
| Miniflux 2026 多个 SSRF/XSS/改密公告（GHSA-fxf9…、GHSA-xwh2…、GHSA-ch38…） | Miniflux Security Advisories | ✅ |

## 1. 定位

> **单容器、单二进制、零外部依赖（SQLite）、默认安全的个人 RSS 阅读器；代理友好、GitHub 一等公民、可以只公开你想公开的那部分。**

- 直接对手是 Miniflux（强制 PostgreSQL）和 yarr（功能窄、仅环境变量代理）。不追 FreshRSS 的功能广度。
- 差异化四柱：①零依赖极小 ②安全默认值 ③代理 + GitHub 源 ④公开集合（Collection）。

### 硬预算（CI 卡死）
| 指标 | 目标 |
|---|---|
| 镜像（压缩） | ≤ 12 MB（Rust musl 静态二进制 + 前端产物，开工后实测校准） |
| 空闲内存 | ≤ 25 MB |
| 冷启动 | ≤ 300 ms |
| 规模 | 500 feeds / 50 万条目流畅 |

## 2. 技术栈（已决策：Rust 后端 + Svelte 5 SPA）

> 调研报告 02 推荐的是 Go；用户最终选择 Rust 全栈后端 + Svelte 前端。版本为 2026-11 crates.io / npm 最新稳定版，开工时锁定。

### 后端
| 层 | 选择 | 说明 |
|---|---|---|
| 运行时 / Web | tokio + **axum 0.8** + tower-http 0.7 | 中间件：压缩、超时、请求体上限、安全头 |
| DB | **rusqlite 0.43（bundled）** | 专用写线程（mpsc 队列）+ 只读连接池；WAL；`PRAGMA user_version` 迁移；FTS5（trigram，v0.2） |
| 解析 | **feed-rs 3.1** | RSS 0.9x/1.0/2.0、Atom、JSON Feed |
| HTML 清洗 | **ammonia 4.2** | 修复畸形 HTML + 严格 allowlist |
| HTTP / 代理 | **reqwest 0.13**（rustls + socks） | 自定义 DNS resolver + connector 做 SSRF 连接时校验；`socks5` 本地解析 / `socks5h` 代理端解析 |
| 公开页模板 | **askama 0.16** | `/p/` 公开集合页服务端渲染、零 JS；RSS/Atom/OPML 输出也用模板 |
| 密码 / 加密 | argon2 0.6（argon2id）、aes-gcm 0.11 | 字段级 AEAD，KEK/DEK |
| 前后端类型 | **ts-rs 12** | Rust DTO → TypeScript 类型，前端编译期对齐 API |
| 静态资源 | rust-embed 8 | 嵌入 Svelte 构建产物，带哈希文件名长期缓存 |
| 日志 | tracing + tracing-subscriber | 统一脱敏层 |
| 构建 | cargo-zigbuild → `x86_64/aarch64-unknown-linux-musl` 静态二进制 | WSL / CI 中构建 |

### 前端
| 层 | 选择 | 说明 |
|---|---|---|
| 框架 | **Svelte 5.59**（runes）+ TypeScript | 编译型，运行时极小 |
| 构建 | **Vite 8** + @sveltejs/vite-plugin-svelte 7 | 构建产物进 rust-embed；开发时 Vite dev server 代理 `/api` 到 axum |
| 应用形态 | 纯 SPA（不使用 SvelteKit SSR） | 路由少（时间线/Feed/文件夹/设置/集合），自写轻量 history 路由或 SvelteKit `adapter-static` SPA 模式，二选一在设计文档定 |
| 样式 | 手写 CSS + CSS 变量（暗色、响应式三栏/单栏） | 不引入 Tailwind |
| 包管理 | pnpm | 仅构建期，运行镜像无 Node |
| PWA | v0.2 manifest；离线后置 | — |

### API 与安全约束
- 管理端 JSON API：`/api/v1/*`，会话 cookie（`__Host-`、HttpOnly、SameSite=Strict）+ 自定义头 CSRF token + Origin 校验。
- CSP：`script-src 'self'`（Vite 产物无内联脚本、无 eval），`frame-ancestors 'none'`；公开页 `script-src 'none'`。
- Feed 正文 HTML 在服务端用 ammonia 清洗后存储；前端用 `{@html}` 渲染**仅限**已清洗字段，其他字段一律文本插值。
- v0.2 的 Google Reader 兼容 API 作为独立路由组 `/api/greader/*`，复用同一服务层。

### 镜像
多阶段：`node`（pnpm build）→ `rust`（cargo-zigbuild musl）→ `gcr.io/distroless/static-debian13:nonroot`；内置 `nanorss healthcheck` 子命令。

## 3. 模块架构

```
crates/ 或 src/（单 crate 起步，按模块分）
  main.rs           装配、子命令（serve / healthcheck / reset-password / rotate-key）
  config            env + 文件配置
  store             SQLite、迁移、写线程、查询
  safehttp          唯一出站入口：SSRF 校验、代理、超时、体积上限、重定向复检
  fetch             调度器、worker、条件请求、自适应间隔、退避、去重
  feed              解析 → 规范化 → 清洗
  github            仓库源类型、Atom/REST、Token、配额
  secret            KEK/DEK 信封加密
  auth              会话、argon2id、CSRF、登录限速
  api               管理端 JSON API（/api/v1）
  public            公开集合：独立投影 DTO、askama HTML/RSS/Atom/JSON Feed/OPML
  opml              导入导出
web/                Svelte 5 + Vite SPA
```

原则：**一个出站入口、一个 HTML 管线、一个密钥服务、公开面与管理面零代码共享模板/查询。**

## 4. 代理设计（调和报告 1 与报告 3 的冲突）

- 报告 1 要“每 Feed 代理”，报告 3 因 Miniflux per-feed proxy SSRF 建议 MVP 不做。
- **方案：代理是“命名实体”**（设置页定义：名称、scheme、host、port、凭据加密），Feed 只能选择 `继承全局 / 直连 / 某个命名代理`，不存在自由文本 proxy URL。单用户 = 管理员，风险可控。
- 代理地址本身允许是内网（`127.0.0.1:1080`、sidecar 容器很常见），只有**目标地址**受 SSRF 约束。
- 两种 DNS 模式（自写 dialer 实现，不依赖 Go 标准库“socks5≡socks5h”）：
  - `socks5`：本地解析 → IP 校验 → 以 IP 发给代理（SSRF 防护完整）。
  - `socks5h`：代理端解析（防 DNS 污染/泄露，国内场景常用）→ 应用层只能做主机名级校验，UI 明确提示“私网防护边界在代理侧”。
- 同时支持 `http`/`https` 代理。失败 **fail-closed**，不静默直连。
- v0.3：代理组 + 组内故障转移 + 健康检查。不做按分类代理（继承关系难排障）。

## 5. GitHub 源设计

- 新源类型 **“GitHub 仓库”**：输入 `owner/repo` → 校验 → 生成子源 `releases`（默认开）、`commits`（默认开，跟踪默认分支）、`tags`（默认关，常与 releases 重复）。
- 传输：Atom（`releases.atom` 等）+ 条件 GET 作为快路径（不耗 API 额度）；REST 用于首次回填、结构化数据和回退。v0.3 加 issues/PR（REST）、discussions（GraphQL）。
- **Token（已决策：只支持单个全局 Token）**：
  - 可选配置；不配置时 Atom 源照常工作，REST 走未认证 60/h（仅回填用，额度紧张时自动降级为纯 Atom）。
  - 保存时 `GET /user` 校验有效性并记录登录名；额度状态从响应头更新，UI 展示剩余/重置时间。
  - 401 → 标记失效并在 UI 告警，GitHub 子源降级为纯 Atom，不无限重试；403/429 → 按 `Retry-After` / `x-ratelimit-reset` 冷却。
  - Token 只发往 `api.github.com`，跨主机重定向剥离 Authorization；加密存储；显示仅末 4 位。
  - 数据表仍按“身份 → 凭据”建模（单行），为将来扩展留余地，但 UI/逻辑只有一个。
  - 引导用户创建 fine-grained PAT：`Public repositories (read-only)`，无额外权限，90–180 天过期。
- 禁止保存 `*.private.atom?token=` 类 URL；私有仓库源永不可公开。

## 6. 数据模型要点

- 单用户：读/星标直接放 `entries`（如 12 个月内要多用户则改 `entry_states`）。
- `folders` 一级（MVP），`feeds.folder_id` 可空。
- `entries` 去重键优先级：Atom id > JSON Feed id > RSS guid > 规范化 link > 内容哈希；`UNIQUE(feed_id, dedupe_key)` + tombstone 防复活。
- `proxies`、`github_identities`、`github_credentials`、`rate_limits(identity, resource)`、`github_repos`、`github_sources`。
- `collections` + `collection_feeds` + `collection_folders`（公开集合）。
- `keyring`（被 KEK 包裹的 DEK）、`sessions`（存哈希）。
- 保留：已读 60 天、未读 180 天、星标永久。

## 7. 抓取引擎默认值

条件请求（ETag/Last-Modified）；自适应间隔（默认 60 min，5 min–24 h，基于近 14 天更新中位数，尊重 ttl/max-age/skipHours，`Retry-After` 最高优先）；±10% 抖动；全局并发 8、单主机 2；连接 10 s / 总 20 s；体积压缩后 5 MiB、解压后 15 MiB；重定向 ≤ 3 次逐跳复检；连续失败指数退避，上限后自动暂停并在 UI 提示。WebSub 不做。

## 8. 公开集合（Collection）

- 一个 Collection = 多选 Feed ∪ 多选文件夹 + 展示设置；可建多个，各自 slug（默认 128-bit 随机，可自定义）。
- 输出：`/p/{slug}` HTML、`.xml` RSS 2.0、`.atom`、`.json` JSON Feed 1.1、`.opml`（可选公开订阅列表）。
- 默认：关闭、`noindex`、隐藏源 URL、显示摘要（全文需显式开启）、不暴露已读/星标/内部 ID。
- 部署（已决策）：与管理端同域，挂在 `/p/` 下，不做独立域名。
- 安全：独立 DTO 查询、`/p/` 下不读取会话、无 JS（`script-src 'none'`）、ETag + `Cache-Control: public, max-age=60`；管理端会话 cookie 用 `__Host-` + `SameSite=Strict`，降低同源公开页被利用的风险。
- 文档写清：随机 slug ≠ 访问控制；需要私密就别公开（v0.3 可加访问口令）。

## 9. 安全基线（MVP 必做，摘自报告 3 P0）

SSRF（IANA 非全局地址表、Unmap、NAT64/6to4/CGNAT/metadata、`Dialer.Control` 连接时校验、逐跳复检）；XML/HTML 资源上限；严格 sanitizer + 标量转义；CSP nonce + `frame-ancestors 'none'`；argon2id + 并发上限 + 登录限速 + dummy hash；`__Host-` cookie + CSRF token + Origin 校验；改密要求旧密码并撤销会话；字段 AEAD（KEK 来自 Docker secret/文件，缺省时首次启动自动生成到 `/data` 并告警）；日志脱敏；容器 nonroot + read_only + cap_drop ALL + no-new-privileges；`govulncheck` + Actions SHA 固定。

## 10. 路线图

| 版本 | 内容 |
|---|---|
| **v0.1 MVP** | 登录、Feed/文件夹、safehttp+SSRF、调度器、解析/清洗/去重、三栏阅读 UI（快捷键、暗色、移动单栏）、OPML、命名代理（SOCKS5/HTTP，全局+每 Feed）、GitHub 仓库源 + 单个全局 Token、公开集合（5 种输出）、保留策略、Docker 加固镜像 |
| v0.2 | Google Reader API 子集（覆盖 Reeder Classic / NetNewsWire / ReadYou / Fluent / FeedMe / Capy）、FTS5 搜索（trigram，中文可用）、媒体代理（不代理 SVG）、全文抓取（readability）、过滤规则（RE2）、PWA manifest |
| v0.3 | Fever API、Passkey/TOTP、反代头认证、代理组故障转移、GitHub issues/PR/discussions、Collection 访问口令、SBOM + cosign |
| 规划中（未排期，暂不实施） | 设备令牌认证 + 跨平台客户端（桌面与移动），评估见 [06-native-client.md](06-native-client.md) |
| 不做 | 多用户、AI 摘要、插件体系、内置 RSSHub 路由、WebSub |

## 11. 决策记录（2026-11-30）

| # | 问题 | 决策 |
|---|---|---|
| 1 | GitHub Token | **只支持单个全局 Token**（见 §5） |
| 2 | 第三方客户端 API | **v0.2** 做 Google Reader 子集，v0.1 仅网页端 |
| 3 | 公开页部署 | **同域 `/p/`**，不做独立域名 |
| 4 | 许可证 | **Apache-2.0** |
| 6 | 技术栈 | **Rust（axum + rusqlite + reqwest + ammonia + feed-rs）+ Svelte 5 SPA**；公开页 askama SSR |
| 5 | 多用户 | 未明确，按单用户设计（读/星标放 `entries`），如有变化需在 v0.1 schema 定稿前提出 |
