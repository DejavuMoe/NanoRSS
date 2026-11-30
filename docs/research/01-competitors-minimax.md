# NanoRSS 竞品与功能地图调研报告

> 调研日期：2026-11-30　｜　数据口径：GitHub API 元数据 + Docker Hub/GHCR Registry manifest 实测层体积（amd64，压缩后）+ 一手源码检视 + 官方文档/社区来源
> 源码检视的默认分支：miniflux `main`、FreshRSS `edge`、yarr `master`、commafeed `master`、selfoss `master`、tt-rss `main`、RSSHub `master`、rss-bridge `master`
> 凡未在源码/官方文档中找到直接证据的，均标注「未核实」。

---

## 一、结论摘要（10 条）

1. **Miniflux 是 NanoRSS 唯一真正的直接对手**，不是 FreshRSS。Miniflux 已具备：SOCKS5/SOCKS5H 代理（源码 `internal/reader/fetcher/request_builder.go:413` 明确 `case "socks5","socks5h"`）、代理轮换（`HTTP_CLIENT_PROXIES`）、分类/文件夹、正则过滤规则、全文抓取、Fever + Google Reader + 自有 REST API、OPML、快捷键、单篇公开分享。NanoRSS 想要的"极小+安全+快"赛道，Miniflux 已经占了先手。
2. **"多个 GitHub Token + 轮换"是当前全竞品空白点**。RSSHub 只支持单个 `GITHUB_ACCESS_TOKEN`（`lib/config.ts`）；Miniflux/FreshRSS/tt-rss/CommaFeed **完全不支持给单个 Feed 带自定义 Authorization 头**（Miniflux 每 Feed 仅可设 User-Agent 与 Cookie）。这是 NanoRSS 目前唯一可验证的独占能力，但也必须承认：它是**窄需求**，不能当唯一卖点。
3. **"部分 Feed/分类公开展示"其实只有 Miniflux 半支持**（只有单篇 share code，`internal/ui/share.go`），其余产品要么没有，要么是"分享到第三方服务"（FreshRSS `app/shares.php`）。分类级/多选级的**只读公开面板**在全竞品中没有成熟实现——这是第二块真空白。
4. **部署门槛差异比功能差异更重要**：Miniflux **只支持 PostgreSQL ≥11**（官方 Requirements 明确写"Only PostgreSQL"），而 yarr/CommaFeed/selfoss 支持 SQLite（yarr 默认 SQLite、CommaFeed 默认嵌入式 H2）。对"个人自托管"场景，**要求用户额外拉一个 Postgres 是 NanoRSS 最容易被骂的点**。
5. **镜像体积实测（压缩后，2026-11-30）**：yarr 9.5MB ≪ miniflux 13.7MB ≪ freshrss:edge-alpine 27.2MB < rsprta/selfoss 34.9MB < supahgreg/tt-rss 45.1MB(+nginx 25.1MB) ≪ freshrss:latest 86.7MB ≈ rss-bridge 92.5MB ≪ commafeed(native) 105–108MB ≪ RSSHub 123.7MB（chromium-bundled 483MB）< commafeed JVM 202–206MB。
6. **内存量级**：Miniflux 官方 README 称"couple of MB of memory"，第三方实测 17–52MiB 空闲（PG 才是大头，批量刷新时可 >150MB，见 miniflux issue #2900）；FreshRSS（PHP+Apache）通常 60–150MB 级；CommaFeed JVM 版数百 MB，native 版显著更低；tt-rss 是四服务栈（DB+php-fpm+nginx+updater），最重；RSSHub 常驻数百 MB（未核实具体值）。
7. **tt-rss 已发生项目交接**：原 tt-rss.org 于 **2025-11-01 关停**，由 `tt-rss/tt-rss`（2025-10-03 从原仓库 fork）延续，镜像改名 `supahgreg/tt-rss`。任何"还在用 old image"的说法都是过期信息。selfoss 则相反：仓库仍活跃，但**正式 release 停在 2.19（2022-10-12）**，官方无 Docker 镜像（仅社区 `rsprta/selfoss`）。
8. **安全记录差异巨大**：Miniflux 默认拒绝内网/回环抓取（`FETCHER_ALLOW_PRIVATE_NETWORKS` 默认关闭）并有反向代理信任网段校验；CommaFeed 默认屏蔽本地资源以防 SSRF；FreshRSS 有 `INTERNAL_HOST_ALLOWLIST` 但**公开安全公告历史明显更重**（HTML 清洗器允许 `data:`/`vbscript:`、密码校验降级到 DES、API CSRF 劫持等）。对"安全"作为核心卖点的 NanoRSS，这直接构成定位优势。
9. **不要试图追平 FreshRSS 的扩展生态**。FreshRSS 的 16.7k star 与扩展生态建立在 12 年 PHP 社区积累上，NanoRSS 用"极小"作承诺，就必须在**明确的功能边界**上把体验做透，而不是把功能表拉长（详见第八节 bluntly 建议）。
10. **生成源（RSSHub/RSS-Bridge）是互补而非竞品**，但它们各自的痛点（路由易碎、许可变更、发布节奏慢）决定 NanoRSS **必须内建轻量抓取能力**，不能假定用户永远自建 RSSHub。

---

## 二、竞品逐个分析

### 2.1 Miniflux（miniflux/v2）— 直接标杆

| 维度 | 事实 | 来源 |
|---|---|---|
| 技术栈 | Go，单二进制 + 静态资源内嵌 | https://github.com/miniflux/v2 |
| 许可 / 热度 | Apache-2.0，9,990★，v2.3.6（2026-11-29） | GitHub API 2026-11-30 |
| 镜像 | `miniflux/miniflux:latest` **13.7MB**（compressed）；`-distroless` 18.7MB | registry manifest 实测 |
| 内存 | 官方："a couple of MB of memory, negligible CPU"；第三方实测 17MiB–52.4MiB 空闲 | https://github.com/miniflux/v2 · https://homelabproof.com/board/ · https://chikewa.com/category/getting-started/ |
| 数据库 | **仅 PostgreSQL ≥11**（硬性） | https://miniflux.app/docs/requirements.html |
| 用户模型 | 单用户为主，但有 users API、ADMIN_USERNAME/CREATE_ADMIN、`AUTH_PROXY_HEADER` 反代免密登录 | https://miniflux.app/docs/configuration.html |
| 分类/文件夹 | 有（Category API，`/v1/categories`） | `internal/api/api.go` |
| 过滤规则 | RE2 正则，Block/Keep，字段级（EntryTitle/URL/Content/Author/Tag/Date），全局 + 每 Feed | https://miniflux.app/docs/rules.html |
| 全文抓取 | 有：Readability + CSS Scraper Rules + "Fetch original content" | https://miniflux.app/docs/ui.html |
| 搜索 | 有，API `?search=`（`internal/api/entry_query.go:64`） | 同上 |
| API 兼容 | 自有 REST API v1（完整）、**Fever**、**Google Reader**（仅子集） | https://miniflux.app/docs/api.html · /docs/fever.html · /docs/google_reader.html |
| OPML | 导入 / 导出（API + Web） | `internal/ui/opml_export.go` |
| PWA / 快捷键 | service worker + 键盘快捷键 | `internal/ui/static/js/service_worker.js` · https://miniflux.app/docs/keyboard_shortcuts.html |
| 公开分享 | **仅单篇 share code 匿名页**；无分类级公开页 | `internal/ui/share.go` |
| **代理** | ① 每 Feed "Fetch via proxy"（`HTTP_CLIENT_PROXY`）② **代理轮换列表**（`HTTP_CLIENT_PROXIES`，逗号分隔）③ 全局 `HTTP_PROXY/HTTPS_PROXY` ④ **支持 SOCKS5 / SOCKS5H** | https://miniflux.app/docs/configuration.html · `internal/reader/fetcher/request_builder.go` · `internal/urllib/url.go` |
| 安全亮点 | 默认拒绝抓取内网/回环（SSRF 防护）；`TRUSTED_REVERSE_PROXY_NETWORKS`；HSTS；Let's Encrypt 自动签发；`HTTP_CLIENT_MAX_BODY_SIZE`/`HTTP_SERVER_MAX_BODY_SIZE` 限流；25+ 集成（Apprise/Ntfy/…） | https://miniflux.app/docs/configuration.html |
| 社区痛点 | ① **必须额外部署 Postgres**（自托管最大摩擦）② 界面极简、扩展性弱 ③ 抓取间隔调整不直观（reddit 反馈 `POLLING_FREQUENCY` 无效）④ 批量刷新时 PG 内存尖峰，可致 OOM（issue #2900） | https://github.com/miniflux/v2/issues/2900 · reddit r/selfhosted |

**判断**：NanoRSS 若只是"更小一点的 Miniflux"，没有生存空间。差异必须落在**代理/GitHub Token/公开面板/零外部依赖**这四点上。

---

### 2.2 FreshRSS（FreshRSS/FreshRSS）— 生态最广

- 技术栈 PHP 8.2+（SimplePie 内嵌，Apache/Nginx），默认分支 `edge`；16,704★，AGPL-3.0，v1.31.0（2026-11-23），**690 open issues**（生态大、待办多）。
- 镜像：`freshrss/freshrss:latest` **86.7MB**，`edge-alpine` **27.2MB**（Alpine 版小得多，官方支持）。
- 数据库：SQLite / MySQL / PostgreSQL；官方 Docker 一键带 Postgres。
- 用户模型：**真多用户**（表单登录 / HTTP Auth 代理委派 / OpenID Connect / 匿名模式），这是它相对 Miniflux 的结构优势。
- 功能：分类、过滤、**XPath 抓取规则**、每 Feed 刷新频率、WebSub、扩展生态（官方 `FreshRSS/Extensions`：Captcha、GridView、ImageProxy、LlmClassification、ReadingTime、Webhook、YouTube 等）、PWA、快捷键、分享到第三方（`app/shares.php`）。
- API：**Google Reader API（官方推荐）** + **Fever API（官方注明"受限、效率较低且安全性较弱"）**。
- **代理：支持 SOCKS5**——`app/Utils/httpUtil.php` 有 `CURLPROXY_SOCKS5 => 'socks5'`，`app/Controllers/feedController.php:189-201` 支持每 Feed 设代理（地址+类型），凭据写在 URL 里；全局在 `config.default.php` 配 `CURLOPT_PROXY`。
- 安全亮点：`INTERNAL_HOST_ALLOWLIST` 默认阻断内网请求。
- **安全债较重**（官方 Security Advisories）：HTML 清洗器允许 `data:`/`vbscript:`、表单认证 `password_verify()` 降级到 DES、API 账号接管（CSRF token 劫持）。见 https://github.com/FreshRSS/FreshRSS/security/advisories
- 痛点：资源占用高、扩展体系学习成本高、**无 per-feed Authorization 头**（GitHub 类 feed 拿不到 token 收益）、公开只读页面缺失、issue 积压多。

---

### 2.3 Tiny Tiny RSS（tt-rss/tt-rss）— 项目已换代

- **重要事实**：原 tt-rss.org **2025-11-01 关停**；社区 fork `tt-rss/tt-rss`（2025-10-03 起）继续维护，镜像 `supahgreg/tt-rss`（**45.1MB**）+ `supahgreg/tt-rss-web-nginx`（25.1MB）；GPL-3.0，895★。
- 技术栈 PHP（Debian stable PHP 版本基线），**PostgreSQL only**；官方文档站点已迁至 `tt-rss/tt-rss.github.io`。
- 插件/主题生态是其最大资产（AF_ 插件体系）。
- API：自有 TtRss API + Google Reader API；社区亦称支持 Fever（**未在源码中逐项核实**）。
- 代理：`classes/Config.php:184` `HTTP_PROXY` → `classes/UrlHelper.php:58` Guzzle `RequestOptions::PROXY`（Guzzle/curl 后端，`socks5://` 可用，**未实测**）。无 GitHub token 能力。
- 痛点：升级必须换镜像（old image 已无人维护）；插件生态在交接中断裂；四服务栈最重；无 per-feed 代理。

---

### 2.4 yarr（nkanaev/yarr）— "极小"的标杆

- 技术栈 Go，单二进制无依赖；MIT，4,111★，v2.9（2026-09-07），**仅 6 个 open issue**（维护极轻）。
- 镜像 `nkanaev/yarr:latest` **9.5MB**（本次调研中最小）。
- 数据库：**SQLite 默认**（`$XDG_CONFIG_HOME/yarr/storage.db`，WAL 模式），可选 PostgreSQL。
- 用户模型：单用户；`-auth user:pass` / `-auth-file`；原生 TLS（`-cert-file`/`-key-file`）；默认只监听 `127.0.0.1:7070`。
- 功能：Feed 列表 / 文章列表 / 文章内容三栏；文件夹（folder）；搜索（限当前选中范围）；**"read here" 全文抓取**；OPML 导入导出；快捷键；Fever API（`/fever`，文档给出 Reeder/ReadKit/Fluent Reader/Unread/Newsflash 兼容表）。
- **无 Google Reader API**（这是它相对 FreshRSS 的最大缺口）；无多用户；无 OPML 带已读状态导出。
- 代理：仅 `src/client/client.go` 的 `http.ProxyFromEnvironment`（环境变量 `HTTP_PROXY/HTTPS_PROXY`，Go 标准库可解析 `socks5://` URL，**未在 yarr 内实测**）；**无 UI 级/每 Feed 代理**。
- 痛点：功能窄、生态小、issue 少（= 社区反馈渠道弱）、无移动端生态对接（仅 Fever）。

---

### 2.5 CommaFeed（Athou/commafeed）— 现代化"Google Reader 味"

- 技术栈 Quarkus(Java) + React/TS，可 GraalVM **native-image** 编译；Apache-2.0，3,657★，v7.5.3（2026-11-19）。
- 镜像（实测）：`athou/commafeed:latest-h2` **107.6MB**、`latest-postgresql` 105.1MB；**JVM 版 202–206MB**。
- 数据库：**4 种**——H2（嵌入式，默认）、PostgreSQL、MySQL、MariaDB → **零外部依赖可跑**，这一点对个人自托管非常关键。
- 用户模型：多用户（宣称支持"数千用户"），有用户不活跃期不刷新等运营级配置。
- 功能：4 种布局、亮/暗主题、RTL、25+ 语言、OPML、REST API、**Fever + Google Reader API**、按规则自动标记已读、推送通知、自定义 CSS/JS、浏览器扩展、快捷键、**隐藏站点不被搜索引擎收录**（`COMMAFEED_HIDE_FROM_WEB_CRAWLERS`）。
- 代理：**未发现出站抓取代理选项**（只有 `commafeed.image-proxy-enabled` 图片代理）；**无 SOCKS 支持**；无 GitHub token 能力。
- 安全亮点：默认阻断本地资源以防 SSRF；Quarkus 强制 host 校验（反代需配 `quarkus.http.proxy.*`）；会话 cookie 加密。
- 痛点：JVM 版内存/启动开销；Quarkus 概念负担；无代理、无 token 是功能硬缺口。

---

### 2.6 Selfoss（fossar/selfoss）— 学术气质、节奏慢

- 技术栈 PHP 8.2+，GPL-3.0，2,480★；**最新 release 2.19 = 2022-10-12**（仓库仍活跃，pushed 2026-11-28，但发版节奏严重放缓）。
- 镜像：官方文档明说**没有官方 Docker 镜像**，只有社区 `rsprta/selfoss`（**34.9MB**）。
- 数据库：SQLite / MySQL / PostgreSQL；单用户为主（多用户靠 auth 扩展）。
- 功能：过滤表达式（原子正则 / 字段级 `title:` `content:` `url:` `author:` `category:` / 取反，字段级与取反需 **2.20**，2.19 仅原子）；Google Reader 风格快捷键（j/k/s/m/o/r…）；REST JSON API（OpenAPI 描述，API 独立语义化版本 6.0.0）；"Spouts"（自写抓取器）生态。
- 代理：**无出站代理选项**（仅 Camo 图片代理）→ 对 SOCKS 需求零支持；无 GitHub token。
- 痛点：发版停滞、缺官方 Docker、API 文档与版本对应需手工追、无代理。

---

### 2.7 Folo（原 Follow，RSSNext/Folo）— 云端 AI 阅读器，非自托管竞品

- 技术栈 TypeScript（跨端客户端 Web/iOS/Android/macOS/Windows/Linux），AGPL-3.0，**39,394★**，desktop/v1.18.0（2026-11-15）。
- 定位：AI 时间线（对文章/订阅源/文件夹提问、日报摘要、翻译、摘要），深度绑定 RSSHub 与多端同步。
- 自托管：仓库主要是**客户端**；后端托管化程度高，**完整自托管后端的可行性未核实** → 不应作为 NanoRSS 的直接竞品，但其"AI/摘要/翻译"功能定义了用户期待水位。
- 对 NanoRSS 的意义：**不要跟进 AI**，那是另一个战场（需要推理成本、云端 GPU 编排）；只考虑"本地、离线、可选"的轻量提炼（例如正文抽取）就够了。

---

### 2.8 Feedbin（参考）— API 设计范式

- 闭源 SaaS，API 文档开源（`feedbin/feedbin-api`，410★，master 分支，文档最后更新 2026-02 仍活跃）。
- API v2 覆盖：subscriptions / entries / unread / starred / taggings / tags / **saved searches** / recently-read / updated / icons / **imports** / **pages**；HTTP Basic 认证；ETag + `Last-Modified` 缓存协商；ISO8601 高精度时间。
- 价值：**它是"RSS 阅读器 API 应该长什么样"的参考实现**，尤其 `saved searches`（保存的搜索）与 `pages`（全文抽取结果）两个概念。NanoRSS 若要做 API，直接对齐这套心智模型成本最低。

---

### 2.9 NewsBlur（参考）— 社交/智能阅读

- 技术栈 Python + Django + MongoDB + Redis，MIT，7,706★，v0.2.2（2026-08-11）。
- 特性：**Intelligence 训练**（like/hide 训练模型）、"Original Site View"、实时推送、分享/社交 feed、官方 iOS/Android 客户端；自托管可行但栈重（MongoDB+Redis）。
- API：自有 API（部分能力与 Premium 绑定）→ 适合作为"分享与公开 feed"设计参考。
- 对 NanoRSS 的意义：NewsBlur 的"公开 feed 分享"是本报告里**离 NanoRSS 需求最近的既有范式**（可给订阅源生成分享链接/公开页面），但它的实现代价（MongoDB+Redis+训练模型）与"极小"完全冲突。

---

### 2.10 RSSHub — 生成源（不是阅读器）

- TypeScript，**47,457★**（本次调研星标最高之一），AGPL-3.0（**2025 年由 MIT 改为 AGPL**，商业集成需注意），每日发版 `v2026.11.30-8794.gaef3383`。
- 镜像：`diygod/rsshub:latest` **123.7MB**；`chromium-bundled` **483.3MB**（带 Chromium 的重版）。
- 代理：**`PROXY_URI` 支持 http / https / socks / socks5 / socks5h**（`lib/utils/proxy/unify-proxy.ts`；Playwright 不支持带认证的 SOCKS，源码中有明确 warning）。
- GitHub：**单个 `GITHUB_ACCESS_TOKEN`**（`lib/config.ts`），在 `github/*` 路由里使用；**没有 token 池/轮换/多 token**。
- 访问控制：`ACCESS_KEY`；缓存 `CACHE_EXPIRE`（默认 300s）、`REQUEST_RETRY`。
- 痛点：路由被目标站反爬打断（维护成本高）；AGPL 许可变更；镜像体积大；单 token 的限流问题无法缓解。

### 2.11 RSS-Bridge — 生成源（桥接器）

- PHP，**9,383★**，**Unlicense**（最宽松），最新 release **2025-08-05**（发版节奏明显慢于 RSSHub），约 **447 个 bridge**。
- 镜像 `rssbridge/rss-bridge:latest` **92.5MB**。
- 代理：全局 `proxy.url` + **按 bridge 开关** `proxy.by_bridge`，实现于 `lib/Configuration.php`、`lib/http.php`（`CURLOPT_PROXY`，走 curl 可用 `socks5h://`）。
- 输出：Atom/RSS/JSON/HTML 多种格式；官方公共实例 `rss-bridge.org/bridge01/`；有缓存层。
- 痛点：发版停滞；部分 bridge 因目标站改版失效；PHP 单体 + 大量 bridge 依赖外部站点，稳定性天然差。

---

## 三、功能矩阵

图例：✅ 官方支持　◐ 部分/受限　❌ 不支持　— 不适用

| 功能 | Miniflux | FreshRSS | tt-rss | yarr | CommaFeed | Selfoss | Folo | Feedbin | NewsBlur | RSSHub | RSS-Bridge |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 技术栈 | Go | PHP | PHP | Go | Java/Quarkus+React | PHP | TS | SaaS | Django | TS | PHP |
| Docker 镜像(压缩) | 13.7MB | 86.7 / 27.2(alpine) | 45.1(+25.1 nginx) | **9.5MB** | 105–108(native)/202–206(JVM) | 34.9(社区) | — | — | 重栈 | 123.7 / 483(chromium) | 92.5 |
| 内存量级 | 极低(17–52MiB) | 中(60–150MB) | 高(四服务) | 极低 | 中~高 | 低 | — | — | 高 | 中~高 | 低~中 |
| 数据库 | 仅 Postgres | SQLite/MySQL/PG | 仅 Postgres | SQLite/PG | H2(嵌入)/PG/MySQL/MariaDB | SQLite/MySQL/PG | 云 | 云 | Mongo+Redis | 无(缓存) | 文件缓存 |
| 单/多用户 | 单为主(+users API) | **多用户** | 单 | 单 | **多用户** | 单 | 多(账号) | 多 | 多 | — | — |
| 分类/文件夹 | ✅ | ✅ | ✅ | ✅ | ✅ | ✅(分类过滤) | ✅ | ✅(标签) | ✅ | — | — |
| 过滤规则 | ✅ RE2 字段级 | ✅ | ✅ | ◐ 简单 | ✅ 规则自动已读 | ✅ 正则(2.19 原子) | ◐ AI | — | ✅ 训练模型 | — | ✅ FilterBridge |
| 全文抓取 | ✅ Readability+CSS | ◐(官方文档未述，扩展/脚本) | ◐ 插件 | ✅ "read here" | ◐ | ◐ | ✅ | ✅ | — | — |
| 搜索 | ✅ API+UI | ✅ | ✅ | ◐ 限当前选择 | ✅ | ✅ | ✅ AI | ✅ saved searches | ✅ | — |
| 自有 REST API | ✅ v1 完整 | ◐ | ✅ | ❌ | ✅ | ✅ OpenAPI | ◐ | ✅ v2 | ✅ | ❌(输出 feed) | ◐ |
| Fever API | ✅ | ◐ 官方称受限 | ◐(社区) | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | — | — |
| Google Reader API | ✅ 子集 | ✅ 推荐 | ✅ | ❌ | ✅ | ❌ | ❌ | ❌ | ❌ | — | — |
| OPML | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | — | — |
| PWA | ◐ SW | ✅ | ◐ | ◐ | ◐ | ◐ | ✅ 原生 App | ✅ App | ✅ App | — | — |
| 快捷键 | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | — | — |
| **公开分享/展示** | ◐ 单篇 share code | ◐ 分享到第三方 | ❌ | ❌ | ◐ 隐藏搜索引擎收录 | ❌ | ✅ 分享 | ✅ pages API | ✅ **可生成分享 feed** | — | — |
| **SOCKS5 代理** | ✅ (socks5/socks5h) | ✅ (CURLPROXY_SOCKS5) | ◐ HTTP_PROXY(Guzzle) | ◐ 环境变量 | ❌ | ❌ | 未核实 | — | 未核实 | ✅ PROXY_URI | ◐ curl proxy |
| **每 Feed 代理** | ✅ + 轮换 | ✅ | ❌ | ❌ | ❌ | ❌ | 未核实 | — | 未核实 | ✅ 全局 | ✅ 全局+按桥 |
| **多 GitHub Token** | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ◐ 依赖 RSSHub 单 token | — | — | ❌ 单 token | ❌ |
| 安全亮点 | SSRF 默认拒内网/反代信任网段/HSTS | 内网白名单 | — | 默认仅监听本地/TLS | 默认屏蔽本地资源/host 校验 | — | — | — | — | ACCESS_KEY | — |
| 许可 | Apache-2.0 | AGPL-3.0 | GPL-3.0 | MIT | Apache-2.0 | GPL-3.0 | AGPL-3.0 | 闭源 | MIT | AGPL-3.0 | Unlicense |

---

## 四、NanoRSS 功能清单（MoSCoW）

### 必须有（Must）— 缺一个就不成立
1. **Docker 自托管，一条 `docker compose up` 起服务**，镜像 ≤ 30MB（对标 yarr/miniflux），零外部数据库依赖（**SQLite 默认**，可选 Postgres）。
2. **SOCKS5 / SOCKS5H 出站代理**：全局 + **按 Feed 覆盖**；凭据从环境变量/secret 文件读取，不入库明文。
3. **GitHub 类 Feed 的多 Token 池**：每个 Token 绑定最小权限（公开仓库只读即可：`public_repo`/无 scope 的 fine-grained token），支持**轮询取用 + 命中 403/429 自动冷却并切下一个 Token**；每个 Feed 可指定"仅用某个 Token"。
4. **RSS 分类/文件夹**（一级即可，允许嵌套为"应该有"），支持按分类批量操作（一键已读/分享）。
5. **过滤规则**：至少支持标题/链接正则的 Block/Keep（RE2 语义，避免 ReDoS），全局 + 每 Feed。
6. **会话安全基线**：密码哈希（argon2/bcrypt）、CSRF 防护、Cookie `HttpOnly+Secure+SameSite`、可选 HTTP Basic 反代免密（仅信任配置网段）、请求体大小限制、**默认禁止抓取内网/回环地址**（SSRF 防护，与 Miniflux/CommaFeed/FreshRSS 对齐）。
7. **OPML 导入/导出**（导出不带已读状态即可，属"应该"；但导出能力属"必须"）。
8. **公开只读展示**：选中的 Feed 或分类生成**公开匿名页**（不可写、无个人数据），可随时开关、可单独吊销。
9. **Fever 或 Google Reader API 二选一**（见下方"待决"）：这是移动端接入的现实门槛，Fever 实现成本最低。

### 应该有（Should）— v1 之后紧跟
10. 自有轻量 REST API（对齐 Feedbin 心智模型：subscriptions / entries / tags / categories / search）。
11. 全文抓取（Readability 式抽取，**本地执行**，可按 Feed 开关）。
12. 全文搜索（SQLite FTS5，Postgres 下用 tsvector）。
13. 键盘快捷键 + 三栏/两栏布局。
14. PWA（可安装 + 离线读已读内容）。
15. 代理健康面板（每个 Token 的用量/冷却状态/最近失败原因）。
16. 内容重写规则（去广告、去追踪参数、强制 https）。
17. 单用户为主，但 API 层预留 `users` 表（可多用户，非 v1 目标）。

### 可以有（Could）— v2+
18. 代理轮换（多代理 IP 池，对标 Miniflux `HTTP_CLIENT_PROXIES`）。
19. WebSub 推送。
20. 规则动作（自动加标签/自动归档/自动标记已读）。
21. 导入 FreshRSS/tt-rss/Miniflux 的数据库或 OPML 迁移路径。
22. 可选本地摘要/翻译（**明确不上云**）。

### 明确不做（Won't — v1）
23. **多用户/团队协作**、社交、点赞/关注他人。
24. **AI 助手/云端 LLM 摘要**（Folo 地盘，成本与定位都不可控）。
25. 插件市场 / 第三方扩展体系（这是 FreshRSS/tt-rss 的十年包袱）。
26. 内置 RSSHub 式"上百个站点路由"（不自造路由；只提供对用户自建 RSSHub/RSS-Bridge 的**订阅与代理友好的对接**）。
27. 内置浏览器/移动 App（PWA + Fever API 足够；原生 App 是另一个物种）。
28. 复杂全文抓取引擎（多引擎/反爬对抗）——只做通用可读性抽取 + 手工 CSS 规则。

---

## 五、差异化定位建议

### 5.1 一句话定位（可直接用）
> **NanoRSS = 一个 20MB 以内、零外部依赖、支持 SOCKS5 与多 GitHub Token、能只公开你想公开的那部分的单用户 RSS 阅读器。**

### 5.2 四根柱子（按"可防守性"排序）

1. **"能公开的部分"**（最强差异化）
   全竞品里只有 Miniflux 有"单篇分享"，其余都是"分享到第三方"。**分类级 / 多选 Feed 的匿名只读面板**目前是空白。它把你的 RSS 从"私人订阅列表"变成"可分享的精选集"——这正是"个人自托管 RSS"最容易被低估的社交/展示需求。注意：公开面板必须默认关闭、逐项开启、带独立吊销 token、且不泄漏未授权 Feed。
2. **"代理友好 + 多 Token"**（最实用）
   SOCKS5 是硬需求（已定），Miniflux/FreshRSS 都能做到但配置繁琐；**多 GitHub Token 池是独占能力**。把它做成可观测的（哪个 Token 在用、还剩多少配额、为什么被降级），这才是"工程感"，不是一个输入框。
3. **"极小 + 零依赖"**（最易感知）
   yarr 9.5MB / Miniflux 13.7MB 是标杆，但它们都要 Postgres 或 SQLite 之外的东西。**NanoRSS 应做到：`docker run` 单容器，镜像 <20MB，内存空闲 <20MB，SQLite 默认，`docker compose` 只含一个服务。** 对 Raspberry Pi / NAS / 家里小主机用户，这是能一句话说服的差异。
4. **"安全默认值"**（最容易做成口碑）
   借鉴并收紧 Miniflux/CommaFeed/FreshRSS 的做法：默认拒绝内网抓取、默认不公开、默认最小权限 GitHub Token 引导（给出生成 fine-grained token 的步骤）、默认严格 CSP + 输出净化（FreshRSS 的 sanitizer 事故是现成教材）、默认 `HttpOnly/Secure/SameSite` Cookie + 可选反代免密且绑定信任网段。

### 5.3 如何"赢过" Miniflux 和 yarr（而不是"赢过" FreshRSS）
- **赢 Miniflux**：它要 Postgres、它没有分类级公开面板、它每 Feed 不能带 Authorization 头、它的代理配置是"环境变量级"而非"每源可控"。→ NanoRSS 的 SQLite 默认 + 公开面板 + Token 池 + 每 Feed 代理，是四个**具体、可演示**的胜利点，而不是"我更轻"。
- **赢 yarr**：yarr 已经 9.5MB 了，比镜像大小没得赢。→ **赢在功能边界**：yarr 没有 Google Reader API、没有公开展示、没有 GitHub token、代理只能靠环境变量。NanoRSS 的"小"必须来自**更少的依赖 + 更完整的安全与分享能力**，而不是"更少的行数"。
- **不要赢 FreshRSS**：它的扩展生态、Apache/PHP 兼容性、成熟 UI 都不是 NanoRSS 该打的仗。看到 FreshRSS 就想抄功能表，是这个项目最大的死亡风险。

### 5.4 三个必须提前想清楚的产品决策
1. **"公开"是核心还是附属？** 若核心 → 它其实更像"自托管的 RSS 精选集发布器"，权限模型（哪些 Feed 公开、公开页是否可索引、是否需要密码）必须在 v1 设计；若附属 → 就退化成 Miniflux 的功能重复品，缺乏差异。建议：**核心，但默认全关**。
2. **Token 池的 UX**：用户要填几个 Token？建议"多 Token 池（每池含多个 Token）+ 每 Feed 可指定池"，并提供"为什么这个池被跳过"的可见反馈。没有反馈的轮换只会让用户以为坏了。
3. **API 兼容选哪个**：Fever（实现轻、移动端 App 生态老但稳定，如 Reeder/Unread/Fluent Reader）vs Google Reader API（生态更大但实现重，且 Miniflux 明确只做子集）。**建议 v1 只做 Fever**（+ 自有 REST API），Google Reader API 放"应该有"。

---

## 六、风险与待决问题

### 风险（按严重度）
1. **需求面过窄的风险（最大）**：多 GitHub Token + SOCKS5 + 分类公开，三项叠加后，实际用户群可能只有"重度自托管 + 有私有 GitHub 仓库 RSS 需求"的小圈子。→ 建议在定位文案中把重心放在"小而安全的私人阅读器 + 可控的公开面板"，Token 池作为"懂的人会爱"的深度功能，而不是主标题。
2. **"极小"与"功能"的内在冲突**：每加一个功能（全文抽取、API、公开面板、PWA）都会侵蚀体积优势。**必须设硬预算**：镜像 ≤20–30MB、空闲内存 ≤25MB、二进制 ≤15MB，且用 CI 卡住。超过就说明在做别人的产品。
3. **安全责任在"公开"上翻倍**：公开面板 = 对外暴露的攻击面（爬虫、扫描器、内容注入）。必须：公开页默认 noindex、严格 CSP、输出净化、不带任何用户标识、不暴露 Feed 原始 URL 中的私密 query token。
4. **代理与 GitHub Token 是 SSRF/凭据泄漏高危面**：走代理的抓取会把内网请求从代理侧发起，Token 池要把 token 绑定到"只允许请求 github.com 域"的出站白名单，避免 Token 被用于任意 URL。
5. **合规/许可**：若参考或链接 RSSHub 路由（AGPL-3.0）、RSS-Bridge（Unlicense）、FreshRSS（AGPL）代码 → 传染风险。**NanoRSS 必须从零写核心代码，只允许协议/格式层面参考。**（RSS 解析、OPML、Fever API 均为事实标准/文档级借鉴，风险低。）
6. **SQLite 单写的并发瓶颈**：多分类 + 大量抓取写入时 SQLite WAL 会成为瓶颈。缓解：批量事务、单一写协程、归档策略（已读 N 天后删除）。若实测不够，再提供 Postgres 选项。
7. **上游生态依赖**：GitHub API 变更、GitHub 对 Atom feed 的支持策略变化，会直接打到你最核心的差异化功能上。要有 fallback（如改用 releases.atom 直抓）。

### 待决问题（需要你拍板）
1. **公开面板的形态**：匿名只读 HTML？要不要 RSS 输出（把"公开的那部分"再生成一个 feed）？要不要每页密码？
2. **GitHub Token 池的粒度**：全局单池 vs 多池？Token 是否绑定域名白名单？是否需要"按仓库路径选择 Token"？
3. **代理模型**：全局代理 / 每 Feed 代理 / 两者（推荐两者，且每 Feed 可覆盖全局）？是否需要代理健康探测与自动故障转移？
4. **API 兼容**：v1 只做 Fever，还是同时做 Google Reader API 子集？
5. **技术栈**：Go（最匹配"极小"，对标 Miniflux/yarr）+ SQLite + 嵌入静态前端；备选 Rust（更小但生态摩擦大）、Node（开发快但体积/内存劣势明显）。**建议 Go。**
6. **是否内建 RSSHub 桥接**：只提供"订阅你的 RSSHub 实例 + 代理友好"（推荐），还是内建少量热门路由（不推荐，等于自造维护债）。
7. **"分类"层级**：一级目录还是允许嵌套？是否需要"智能分类"（按规则自动归类）？
8. **目标运行环境**：是否以 Raspberry Pi / ARM 小主机为一等公民（决定是否要 arm64 镜像与低功耗轮询）？
9. **多用户**：v1 明确单用户，还是保留数据模型上的用户隔离（成本很低，保留更安全）？
10. **验收指标**：请给出可量化的目标（如"镜像 ≤20MB、空闲 RSS ≤20MB、冷启动 ≤200ms、1000 Feed 抓取 CPU 峰值 ≤50%"），否则"极小"会在迭代中悄悄失守。

---

## 七、主要参考链接

**官方文档**
- Miniflux 文档：https://miniflux.app/docs/ ｜ 配置（代理）：https://miniflux.app/docs/configuration.html ｜ 规则：https://miniflux.app/docs/rules.html ｜ Fever：https://miniflux.app/docs/fever.html ｜ Google Reader：https://miniflux.app/docs/google_reader.html ｜ 需求：https://miniflux.app/docs/requirements.html
- FreshRSS 文档：https://freshrss.github.io/FreshRSS/ ｜ Docker：https://github.com/FreshRSS/FreshRSS/blob/edge/Docker/README.md ｜ 安全公告：https://github.com/FreshRSS/FreshRSS/security/advisories ｜ 扩展仓库：https://github.com/FreshRSS/Extensions
- tt-rss（交接后）：https://github.com/tt-rss/tt-rss ｜ 文档：https://github.com/tt-rss/tt-rss.github.io
- yarr 文档：https://nkanaev.github.io/yarr/en/ ｜ Fever：https://nkanaev.github.io/yarr/en/configuration/fever/ ｜ 存储：https://nkanaev.github.io/yarr/en/configuration/storage/
- CommaFeed：https://github.com/Athou/commafeed ｜ 配置文档：https://athou.github.io/commafeed/documentation/
- Selfoss 文档：https://selfoss.aditu.de/wiki/ ｜ API：https://github.com/fossar/selfoss/blob/master/docs/api-description.json
- Folo：https://github.com/RSSNext/Folo ｜ https://app.folo.is
- Feedbin API：https://github.com/feedbin/feedbin-api
- NewsBlur：https://github.com/samuelclay/NewsBlur
- RSSHub：https://github.com/DIYgod/RSSHub ｜ https://docs.rsshub.app
- RSS-Bridge：https://github.com/RSS-Bridge/rss-bridge ｜ https://rss-bridge.github.io/rss-bridge/

**数据与口碑来源**
- Docker Hub 镜像标签/体积：https://hub.docker.com/r/miniflux/miniflux ｜ /r/freshrss/freshrss ｜ /r/nkanaev/yarr ｜ /r/athou/commafeed ｜ /r/supahgreg/tt-rss ｜ /r/rsprta/selfoss ｜ /r/rssbridge/rss-bridge ｜ /r/diygod/rsshub
- 内存实测参考：https://homelabproof.com/board/ ｜ https://selfhostatlas.com/reports/self-hosted-app-idle-ram-2026 ｜ https://chikewa.com/category/getting-started/
- Miniflux 内存/OOM issue：https://github.com/miniflux/v2/issues/2900
- 社区对比讨论：https://www.reddit.com/r/selfhosted/comments/1s68a02/new_rss_reader_needed/ ｜ https://www.reddit.com/r/selfhosted/comments/1riapc6/been_selfhosting_everything_for_2_years_but_my/
- 第三方横评（口径需自行验证）：https://selfhosting.sh/compare/freshrss-vs-miniflux/ ｜ https://www.ssdnodes.com/learn/self-hosted-rss-readers-compared

---

**未核实清单（写代码前请补验）**：① FreshRSS 是否真正内置全文抽取（我在 `edge` 分支源码与 docs 中未找到 readability 实现，第三方文章的说法存疑）；② tt-rss 的 Fever API 支持；③ CommaFeed / selfoss / NewsBlur 是否存在未在源码中检出的代理入口；④ yarr 的 `socks5://` 环境变量代理是否真能跑通；⑤ Folo 后端完整自托管可行性；⑥ Miniflux SOCKS5 支持的引入版本号（`main` 分支已确证）；⑦ Miniflux `HTTP_CLIENT_PROXIES` 的具体行为与版本。

---

未做：没有实机部署任何竞品做内存压测（沙箱内无 Docker/WSL 权限），也没有逐个核对每个项目的完整 issue 列表来量化社区痛点占比——内存数字来自官方声明与第三方实测的公开汇总，可能与你自己的机器差异很大。风险在于：若 Miniflux 近期把 SOCKS5 与公开面板补齐，NanoRSS 唯一的"独占窗口"就会关闭，所以公开面板和 Token 池应优先于其它功能开工。