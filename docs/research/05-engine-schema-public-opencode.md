# NanoRSS 技术调研报告：抓取引擎、数据模型、公开展示与生态兼容

> 调研日期：2026-11-30  
> 证据优先级：`[规范]` RFC/W3C/WHATWG > `[官方]` 项目文档/源码 > `[样本]` 单个实现的做法 > `[判断]` 综合判断。未做运行时验证的标 **“未核实”**。  
> 完整扩展版已保存到 `NanoRSS-技术调研-抓取数据模型与生态.md`（含全部参考链接与细节）。

**先说人话。** 把 NanoRSS 想成一个邮局：抓取引擎是邮差，数据模型是仓库货架，公开集合是临街橱窗，API 是给别的 App 开的取件窗口。邮差要有礼貌（条件请求、退避、限速），货架要有稳定编号（去重），橱窗不能把仓库钥匙一起摆出去（隐私），取件窗口不要一次开三个（API 优先级）。

---

## 结论摘要（10 条）

1. **抓取的核心不是“解析 RSS”，而是“有礼貌的调度器 + 稳定身份 + 失败隔离”。** 条件请求、`Retry-After`、按域限速、自动停用这四件事做不对，其他功能都是沙上建塔。
2. **自适应轮询建议：默认 60 分钟；根据最近更新间隔把下限压到 5–15 分钟、上限 24 小时。** `ttl`、`Cache-Control: max-age` 只作为“不要早于”的下限；`skipHours`/`skipDays` 是否决项；`Retry-After` 优先级最高。
3. **WebSub 不值得进 MVP。** 它要求公网 HTTPS callback、challenge/lease/HMAC，且大量 Feed 没有 hub。单用户自托管先把轮询做稳，比追“秒级更新”划算。
4. **去重身份按优先级：Atom `id` > JSON Feed `id` > RSS `guid`（不透明字符串）> 规范化 link > 内容哈希。** 存 `dedupe_key`，唯一约束 `(feed_id, dedupe_key)`；删除后用 tombstone 防止旧条目“复活”成未读。
5. **数据模型：SQLite + WAL；`feeds.folder_id` 单文件夹；读/星标直接放 `entries`；公开集合用 `collections` + 两个 join 表。** 这是单用户定位下最小的完整模型。
6. **公开集合不是隐私功能。** `noindex`、随机 slug、隐藏源 URL 都只是降低被发现概率；真正的私密必须加认证，并对匿名请求返回 404，而不是 403。
7. **API 优先级：P0 = Google Reader/FreshRSS 兼容子集；P1 = Fever；P2 = Miniflux REST；P3/不做 = Feedbin。** GReader 一款协议覆盖 Reeder Classic、NetNewsWire、ReadYou、Fluent Reader、FeedMe、Capy Reader 六款。
8. **GReader 是“脏但覆盖广”，Fever 是“干净但能力弱”，Miniflux 是“干净但覆盖窄”。** 不要三个一起上；先用真实客户端把 GReader 跑通。
9. **前端：桌面三栏、移动单栏；`j/k/o/Enter/v/m/s/r/?/Esc`；单键快捷键必须可关闭或可重映射（WCAG 2.1.4）。** 分页用 cursor + “加载更多”；PWA manifest 可做，Service Worker 离线不做。
10. **MVP 最小闭环：Docker + SQLite + 单用户登录 + OPML 导入导出 + 文件夹 + 条件抓取/退避/去重 + 读/星标 + 列表/阅读页 + 快捷键 + 暗色 + 公开集合（HTML/Atom/RSS/JSON Feed/OPML）+ SOCKS5 + GitHub Token 池。** WebSub、全文抓取、标签/过滤、多级文件夹、离线、Fever/Miniflux API 全部后置。

---

## 一、抓取引擎

### 1.1 条件请求

每个 Feed 存 `ETag` 和 `Last-Modified`，下次同时带：

- `If-None-Match: <原样保留 W/ 前缀>`
- `If-Modified-Since: <Last-Modified>`

`304` 视为成功：更新 `last_fetch_at`/`next_fetch_at`，不要清空已有的验证器（304 可以不带这些头），也不要用旧 body 重新解析。

要点：

- `If-None-Match` 使用弱比较；`ETag` 不要自己规范化。[RFC 9110 §13.1.2](https://www.rfc-editor.org/rfc/rfc9110.html#section-13.1.2)
- 同时带两者时，`If-None-Match` 优先。[RFC 9111 §4.3.1](https://www.rfc-editor.org/rfc/rfc9111.html#section-4.3.1)
- 有些服务器返回永远不变的 ETag 或过期的 Last-Modified。条件请求是优化，不是正确性保证；建议每 24 小时或每 N 次 304 后做一次无条件全量抓取。Media Cloud 的抓取器甚至默认关闭条件请求来规避坏服务器。[样本](https://github.com/mediacloud/rss-fetcher/blob/main/fetcher/config.py)
- 304 也可能带新的 `Cache-Control`/`ETag`，要更新存储的响应头。

### 1.2 自适应轮询

```text
base = 60 分钟
observed = 最近 14 天新条目到达间隔的中位数（至少 3 条才启用）
target = clamp(observed / 2, 5 分钟, 24 小时)
floor = max(RSS ttl, HTTP max-age)   // 有就取，没有就是 0
next = now + max(target, floor)
如果落在 skipHours / skipDays 的禁止窗口，推到下一个允许时间
next = min(next, now + 24 小时)
```

- `ttl` 是 RSS 的“建议缓存分钟数”，不是“必须每 N 分钟抓一次”。[RSS 2.0](https://www.rssboard.org/rss-specification)
- `Cache-Control: max-age` 是新鲜期，不是抓取承诺。[RFC 9111 §5.2.2.1](https://www.rfc-editor.org/rfc/rfc9111.html#section-5.2.2.1)
- `skipHours` 是 GMT 的 0–23 小时，`skipDays` 是星期名。[RSS skipHours/skipDays](https://www.rssboard.org/skip-hours-days)
- 下限 5 分钟、上限 24 小时是工程判断。Miniflux 的 `entry_frequency` 调度器也是 5–1440 分钟；默认轮询 60 分钟。[Miniflux 配置](https://miniflux.app/docs/configuration.html)
- 手动刷新要绕过调度，但按 Feed 限速（例如 60 秒一次）。
- 加 ±10% 抖动，避免整点同时抓几百个 Feed。
- 自适应轮询会漏掉突发新闻；要有手动刷新、按分类刷新、“最近 24 小时活跃 Feed 临时加速”的兜底。

补充：Miniflux 从 2.0.50 起支持 `ttl`，实际延迟取 `ttl`、`Cache-Control`、`Expires` 的最大值；但它对 `skipHours`/`skipDays` 只是解析，调度器未使用（源码检查，非官方文档）。NanoRSS 如果做这两个标签，属于比 Miniflux 更严格，不是照抄。[Miniflux 2.0.50](https://miniflux.app/releases/2.0.50.html)

### 1.3 429/503 退避

优先级：

1. **`Retry-After` 最优先。** 它可以是秒数或 HTTP-date；`503` 和 `429` 都可能带它。[RFC 9110 §10.2.3](https://www.rfc-editor.org/rfc/rfc9110.html#section-10.2.3)、[RFC 6585 §4](https://www.rfc-editor.org/rfc/rfc6585.html#section-4)
2. **没有 `Retry-After` 时，指数退避 + 抖动。** 例如 5 分钟起步，×2，封顶 6 小时，full jitter。
3. **超过封顶值就暂停该 Feed**，记录 `disabled_reason=rate_limited`。
4. **429/503 不直接计入“永久错误”计数**；连续多次才升级为暂停。

区分：`429` 是限流；`503` 是过载/维护，也可能是 CDN/WAF 拦截；`403` 可能是权限问题，也可能是 GitHub secondary rate limit（带 `retry-after`）。`stale-if-error` 只覆盖 `500/502/503/504`，不覆盖 `429`，而且它是 HTTP 缓存语义，不是抓取器的免死金牌。[RFC 5861](https://www.rfc-editor.org/rfc/rfc5861.html)

### 1.4 并发与按域名限速

| 参数 | 建议值 | 依据 |
|---|---:|---|
| 全局并发 | 8–16 | Miniflux 默认 `WORKER_POOL_SIZE=16` |
| 单主机并发 | 1–2 | HTTP/1.1 只说“应当限制”，没给数字；样本常用 2 |
| 单主机最小间隔 | 1–5 秒 | 工程判断；有 `Crawl-delay` 时取更大值 |
| 连接超时 | 10 秒 | 工程判断 |
| 总超时 | 20 秒 | Miniflux 默认 `HTTP_CLIENT_TIMEOUT=20` |
| 最大响应体 | 10–15 MiB | Miniflux 默认 15 MiB |
| 最大重定向 | 5 次 | 工程判断 |

- 用全局信号量 + 每个 host 的令牌桶；host 最好按 eTLD+1 合并。
- **一个 Feed 被 429，整个 host 进入冷却**，否则同一站点的其他 Feed 会继续撞墙。
- `Crawl-delay` 不是 RFC 9309 的标准字段，但既然有就当日志提示。[RFC 9309](https://www.rfc-editor.org/rfc/rfc9309.html)
- DNS 缓存要短（30–60 秒），防止 DNS rebinding；每次重定向后重新做 SSRF 检查。

### 1.5 WebSub：值得知道，但不值得 MVP 做

WebSub 是 W3C Recommendation，当前版本日期 **2026-06-02**，前身是 PubSubHubbub。[W3C WebSub](https://www.w3.org/TR/websub/)

流程：发现 `hub`/`topic` → POST `hub.mode=subscribe` + `hub.callback` + `hub.secret` → 回显 `hub.challenge` → 推送时校验 `X-Hub-Signature` → lease 到期前续订。

成本：公网 HTTPS callback、challenge/lease/重放/HMAC/topic 校验、订阅状态机；很多 Feed 没有 hub；仍然要保留轮询兜底。单用户自托管没有稳定公网入口时，直接跳过。等有“公开集合 + 公网域名 + 反向代理”再做，作为每 Feed 可选开关。

### 1.6 条目去重

按优先级取，**一旦生成就存下来，不要每次重新计算**：

1. **Atom `id`**：永久、唯一、大小写敏感的 IRI；不要解析，不要相对化。[RFC 4287 §4.2.6](https://www.rfc-editor.org/rfc/rfc4287.html#section-4.2.6)
2. **JSON Feed `id`**：规范要求必填，字符串；直接当不透明 ID。[JSON Feed 1.1](https://www.jsonfeed.org/version/1.1/)
3. **RSS `guid`**：不透明字符串；`isPermaLink` 默认 true，但它只是“可以当链接”的提示，不是保证。不要对 guid 做 URL 规范化。[RSS 2.0](https://www.rssboard.org/rss-specification)
4. **规范化 link**：解析相对 URL、去掉 fragment、scheme/host 小写、去掉默认端口；谨慎去掉 `utm_*`。
5. **内容哈希**：`sha256(normalize(title) + published_at + normalize(content_text))`。只在前四者都没有时用，不要用 Readability 输出做哈希。

存储：`entries.guid` 存原始值，`entries.dedupe_key` 存最终键，唯一约束 `(feed_id, dedupe_key)`。默认按 Feed 去重；跨 Feed 相同文章在展示层合并，不要因此丢数据。删除/保留清理后写 `entry_tombstones(feed_id, dedupe_key)`，防止旧条目被重新插入成未读。同一条目再次出现时，如果 Feed 的 `updated` 更新了，就更新内容，但保留 `read_at`/`starred_at`。

### 1.7 编码检测

XML/RSS/Atom 的解析顺序：

1. BOM（UTF-8/UTF-16）。
2. HTTP `Content-Type` 的 `charset`。
3. XML 声明。
4. 启发式检测（chardet/WHATWG encoding），记录“曾纠正编码”。

依据：[RFC 7303 §3.2](https://www.rfc-editor.org/rfc/rfc7303.html#section-3.2)、[XML 1.0 §4.3.3](https://www.w3.org/TR/xml/#charencoding)、[WHATWG Encoding](https://encoding.spec.whatwg.org/)。

实践：按字节读，不要先 `string(body)`；HTML 内容可能和 Feed 编码不同，进入正文时按 HTML 的 `<meta charset>`/HTTP 头重新判断；JSON Feed 要求 UTF-8；非法字节用 U+FFFD 替换并记录，不要静默丢整篇；解码失败进 `last_error`，不要无限重试坏字节。

### 1.8 相对链接

基准按优先级：重定向后的最终 URL → `Content-Location` → `xml:base` → HTML `<base href>`。

改写：条目 `link`、`guid`（仅当 `isPermaLink=true` 且要展示时，原始 guid 仍保留）、`enclosure`、`media:content`、`media:thumbnail`、正文 HTML 的 `href`/`src`/`srcset`/`poster`/`cite`。

规则：用 [RFC 3986 §5](https://www.rfc-editor.org/rfc/rfc3986.html#section-5) 的解析算法；**不要解析 Atom `id`**（它是身份，不是地址）；只允许 `http`/`https`/`mailto`，正文禁止 `javascript:`、`data:`；入库存绝对 URL，同时保留原始值用于排查；解析失败不要丢条目，标“链接可能失效”。

### 1.9 全文抓取

建议做成 **每 Feed 可选 + 单篇手动触发**，不要默认全量抓。

管线：同一套 HTTP 客户端抓文章页（同样的超时、大小、重定向、SSRF、代理限制）→ 解析 HTML → Readability 提取正文（Mozilla Readability 是 Firefox Reader View 的独立实现，Apache-2.0，README 明确提醒输出要清洗）[Mozilla Readability](https://github.com/mozilla/readability) → sanitizer 清洗（Go 常用 `bluemonday`）→ 改写相对链接 → 存 `full_text_html` + `full_text_text` + `full_text_fetched_at`。

注意：`go-shiori/go-readability` 已归档（未核实继任者）；Readability 输出跨版本会变，**不要拿它做去重键**；自动全文抓取要尊重 `robots.txt` 并按文章域名限速；付费墙、登录墙、JS 渲染页 MVP 直接失败并提示，不要上 Playwright；公开集合展示全文注意版权，默认只展示 Feed 摘要。

### 1.10 favicon

发现顺序：`<link rel="icon">` → `apple-touch-icon` → 兜底 `/favicon.ico`（HTML 标准说用户代理“可以”取，不是必须）。[HTML link type icon](https://html.spec.whatwg.org/multipage/links.html#link-type-icon)

实现：图标 URL 可能跨域，必须走同一套 SSRF 防护和代理；限制 100–200 KB；只接受 PNG/ICO/JPEG/WebP，**MVP 拒绝 SVG**（可含脚本）；校验 magic bytes，不只看 `Content-Type`；存 `feed_icons(hash, mime, data)`，用 `/icon/{hash}` 长缓存，不要热链原站；失败显示首字母占位图，不要无限重试。

### 1.11 错误计数与自动停用

| 类型 | 例子 | 处理 |
|---|---|---|
| 临时网络 | DNS、TLS、代理、超时 | 退避，连续 10 次再暂停 |
| 限流 | 429、503、GitHub secondary limit | 按 `Retry-After` 退避，不计入永久错误 |
| 认证 | 401、403 | 3 次后暂停，提示检查 Token/代理 |
| 不存在 | 404、410 | 不要删 Feed；逐步降到 24 小时，7 天后暂停 |
| 解析 | XML 坏、编码坏、非 Feed | 3 次后暂停（Miniflux 默认 `POLLING_PARSING_ERROR_LIMIT=3`） |
| 手动 | 用户暂停 | 只能手动恢复 |

**暂停 ≠ 删除。** 保留最后成功的内容和 Feed 配置，允许一键重试；成功（200 或 304 + 可解析）后 `error_count` 归零；UI 显示最后成功时间、最后错误、下次重试时间、暂停原因；不要对 404 立刻停用。

### 1.12 安全边界

- **XXE**：XML 解析器禁用 DTD 和外部实体。
- **HTML 清洗**：脚本、`on*` 事件、`javascript:`、危险 `iframe` 全部去掉；严格 allowlist。
- **CSP**：`default-src 'self'`；图片要么 `'self' data: https:`，要么全部走图片代理；禁止内联脚本。
- **SSRF**：拒绝 loopback、私有网段、link-local、云元数据地址（`169.254.169.254`）；重定向后重新检查；解析 DNS 后检查所有 A/AAAA，防 rebinding。
- **大小限制**：Feed 10–15 MiB、文章 5 MiB、图标 200 KB、单次最多解析 N 条、标题/正文最大长度。
- **超时与取消**：每个请求带 context，代理卡住要能退出。
- **日志脱敏**：URL 里的 `token`、`api_key`、代理密码不能进日志。
- **图片代理**（可选）：防读者 IP 泄露给第三方站点，也防混合内容；MVP 可先不做，用 CSP 限制。

### 1.13 GitHub Feed 与多 Token 池

| 方式 | 优点 | 缺点 |
|---|---|---|
| `https://github.com/{owner}/{repo}/releases.atom` | 无需 Token、简单、通常有 ETag | 属于网页产品行为，不是 REST API 合同；私有仓库不行 |
| `https://github.com/{owner}/{repo}/commits/{branch}.atom` | 同样简单 | 同上；输出可能被网页改版影响 |
| REST `/repos/{owner}/{repo}/releases` | 官方 API、支持私有仓库、可用条件请求 | 消耗 rate limit；需要 Token |
| REST `/repos/{owner}/{repo}/commits` | 官方 API | 同上；分页和字段更多 |

**建议：** 公开仓库优先用 `.atom`（便宜、无需 Token）；需要私有仓库、稳定字段、精确分页时用 REST + 多 Token 池。不要把所有 GitHub Feed 都强行走 API，那会白白烧配额。

多 Token 池：

- Token 用 **fine-grained PAT**，只给 Public repositories（或指定仓库）的 **Contents: read**；不需要 `repo` 全权限。[GitHub 权限文档](https://docs.github.com/en/rest/authentication/permissions-required-for-fine-grained-personal-access-tokens)
- 每个 Token 记录 `remaining`、`reset_at`、`cooldown_until`、`last_used_at`；优先用剩余多、最近少用的。
- 收到 `403/429` 且 `x-ratelimit-remaining: 0` 或带 `retry-after`：把 Token 停到 `reset_at`/`retry-after`，换下一个。
- 收到 `401`：Token 失效，禁用并告警。
- **条件请求返回 304 不计入 GitHub 主 rate limit**（官方文档明确）。所以 ETag 在 GitHub 场景特别值钱。[GitHub rate limits](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api)
- Token 加密存 DB（AES-GCM，密钥来自环境变量/Docker secret），或只放环境变量；不要明文进 SQLite、日志、公开 OPML。
- 公开集合永远不能输出 Token；Feed URL 里如果带 Token，必须剥离。

### 1.14 推荐默认参数

| 项 | 默认 | 说明 |
|---|---:|---|
| 轮询间隔 | 60 分钟 | Miniflux 默认 |
| 最小间隔 | 5 分钟 | 活跃 Feed 下限 |
| 最大间隔 | 24 小时 | 死 Feed 上限 |
| 全局并发 | 16 | 可调 |
| 单 host 并发 | 2 | 可调 |
| 请求超时 | 20 秒 | 连接 10 秒 |
| 最大 body | 15 MiB | 可调 |
| 解析错误上限 | 3 | 连续 |
| 429 初始退避 | 5 分钟 | 无 `Retry-After` 时 |
| 退避上限 | 6 小时 | 超过则暂停 |
| 保留：已读 | 60 天 | Miniflux 默认 |
| 保留：未读 | 180 天 | Miniflux 默认 |
| 星标 | 永久 | 不自动清理 |

---

## 二、数据模型

### 2.1 设计原则

- **SQLite + WAL**：读不阻塞写，写串行化；适合单用户。不要把 DB 放 NFS/SMB。[SQLite WAL](https://www.sqlite.org/wal.html)
- **内部 ID 用整数，公开 ID 用不透明字符串**：GReader 需要数字 Feed ID 或 `feed/<url>`；网页 URL 不要暴露自增 ID。
- **时间统一用 Unix 秒（UTC）**：GReader 边界转微秒；RSS/Atom 输出转 RFC 3339/RFC 822。
- **JSON 列用 SQLite JSON1**：`skip_hours`、`filter_rules_json`、`enclosures_json` 这类不需要索引的字段，别急着建表。[SQLite JSON1](https://www.sqlite.org/json1.html)
- **HTML 存清洗后的结果，纯文本单独存**：FTS 和摘要都需要纯文本。
- **软删除用于“用户删除/撤销”，硬删除用于保留清理**：两者都配 tombstone。

### 2.2 单用户还是多用户：现在就要下注

推荐 MVP **读/星标状态直接放 `entries`**：

- 查询简单：时间线不用 join 状态表。
- 单用户定位下，`user_id` 是纯负担。
- 将来多用户：新建 `entry_states(user_id, entry_id, read_at, starred_at)`，把现有状态回填给 user 1，再改查询。不是不可逆的灾难。

但如果判断 **12 个月内一定多用户**，现在就上 `entry_states`。这个决定没有中间态。

### 2.3 SQLite schema 草案

```sql
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
PRAGMA synchronous = NORMAL;
PRAGMA busy_timeout = 5000;
PRAGMA temp_store = MEMORY;
-- 新库建表前设置；已有库需要 VACUUM 才切换
PRAGMA auto_vacuum = INCREMENTAL;

CREATE TABLE app_settings (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
) WITHOUT ROWID;

CREATE TABLE folders (
  id         INTEGER PRIMARY KEY,
  parent_id  INTEGER REFERENCES folders(id) ON DELETE CASCADE,
  name       TEXT NOT NULL,
  position   INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
);
-- 同级重名；SQLite 中 NULL 在唯一索引里彼此不同，所以根目录另建部分索引
CREATE UNIQUE INDEX folders_sibling_uq ON folders(parent_id, name);
CREATE UNIQUE INDEX folders_root_uq    ON folders(name) WHERE parent_id IS NULL;

CREATE TABLE feeds (
  id               INTEGER PRIMARY KEY,
  folder_id        INTEGER REFERENCES folders(id) ON DELETE SET NULL,
  title            TEXT NOT NULL,
  feed_url         TEXT NOT NULL,
  site_url         TEXT,
  description      TEXT,
  format           TEXT NOT NULL DEFAULT 'unknown'
                   CHECK (format IN ('rss','atom','json','unknown')),

  etag             TEXT,
  last_modified    TEXT,
  ttl_minutes      INTEGER,
  skip_hours       TEXT,              -- JSON array [0..23]，GMT
  skip_days        TEXT,              -- JSON array ["Monday", ...]
  cache_max_age    INTEGER,           -- 秒

  next_fetch_at    INTEGER NOT NULL DEFAULT 0,
  last_fetch_at    INTEGER,
  last_success_at  INTEGER,
  last_http_status INTEGER,

  error_count      INTEGER NOT NULL DEFAULT 0,
  last_error_kind  TEXT,
  last_error       TEXT,
  disabled         INTEGER NOT NULL DEFAULT 0,
  disabled_reason  TEXT,

  fetch_full_text  INTEGER NOT NULL DEFAULT 0,
  proxy_key        TEXT,              -- 引用配置文件里的代理名，不存密码
  use_github_token INTEGER NOT NULL DEFAULT 1,
  user_agent       TEXT,

  filter_rules_json TEXT,             -- 简单规则数组
  opml_category     TEXT,             -- 导入时保留的原始路径
  created_at        INTEGER NOT NULL,
  updated_at        INTEGER NOT NULL
);
CREATE UNIQUE INDEX feeds_url_uq     ON feeds(feed_url);
CREATE INDEX        feeds_due_idx    ON feeds(next_fetch_at) WHERE disabled = 0;
CREATE INDEX        feeds_folder_idx ON feeds(folder_id);

CREATE TABLE entries (
  id                 INTEGER PRIMARY KEY AUTOINCREMENT,
  feed_id            INTEGER NOT NULL REFERENCES feeds(id) ON DELETE CASCADE,
  dedupe_key         TEXT NOT NULL,
  guid               TEXT,
  url                TEXT,
  title              TEXT NOT NULL DEFAULT '',
  author             TEXT,
  published_at       INTEGER,
  feed_updated_at    INTEGER,
  first_seen_at      INTEGER NOT NULL,

  content_html       TEXT,
  content_text       TEXT NOT NULL DEFAULT '',
  summary            TEXT,
  image_url          TEXT,
  enclosures_json    TEXT,
  categories_json    TEXT,            -- Feed 自带的 category

  read_at            INTEGER,
  starred_at         INTEGER,
  deleted_at         INTEGER,

  full_text_html     TEXT,
  full_text_fetched_at INTEGER,

  UNIQUE(feed_id, dedupe_key)
);

-- 时间线：COALESCE(published_at, first_seen_at) 是统一排序键
CREATE INDEX entries_timeline_idx
  ON entries(COALESCE(published_at, first_seen_at) DESC, id DESC)
  WHERE deleted_at IS NULL;

CREATE INDEX entries_feed_timeline_idx
  ON entries(feed_id, COALESCE(published_at, first_seen_at) DESC, id DESC)
  WHERE deleted_at IS NULL;

CREATE INDEX entries_unread_idx
  ON entries(feed_id, COALESCE(published_at, first_seen_at) DESC)
  WHERE read_at IS NULL AND deleted_at IS NULL;

CREATE INDEX entries_starred_idx
  ON entries(starred_at DESC)
  WHERE starred_at IS NOT NULL AND deleted_at IS NULL;

CREATE INDEX entries_retention_idx
  ON entries(COALESCE(published_at, first_seen_at))
  WHERE starred_at IS NULL AND deleted_at IS NULL;

CREATE INDEX entries_url_idx
  ON entries(url)
  WHERE url IS NOT NULL AND deleted_at IS NULL;

CREATE INDEX entries_deleted_idx
  ON entries(deleted_at)
  WHERE deleted_at IS NOT NULL;

-- 保留清理/用户删除后，防止源站旧条目重新变成未读
CREATE TABLE entry_tombstones (
  feed_id    INTEGER NOT NULL REFERENCES feeds(id) ON DELETE CASCADE,
  dedupe_key TEXT NOT NULL,
  deleted_at INTEGER NOT NULL,
  PRIMARY KEY (feed_id, dedupe_key)
) WITHOUT ROWID;

CREATE TABLE feed_icons (
  feed_id    INTEGER PRIMARY KEY REFERENCES feeds(id) ON DELETE CASCADE,
  hash       TEXT NOT NULL,
  mime       TEXT NOT NULL,
  data       BLOB NOT NULL,
  fetched_at INTEGER NOT NULL
);
CREATE INDEX feed_icons_hash_idx ON feed_icons(hash);

-- 用户标签（MVP 可后置）
CREATE TABLE tags (
  id         INTEGER PRIMARY KEY,
  name       TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX tags_name_uq ON tags(name COLLATE NOCASE);

CREATE TABLE entry_tags (
  entry_id INTEGER NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  tag_id   INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
  PRIMARY KEY (entry_id, tag_id)
) WITHOUT ROWID;
CREATE INDEX entry_tags_tag_idx ON entry_tags(tag_id, entry_id);

-- 公开展示
CREATE TABLE collections (
  id                INTEGER PRIMARY KEY,
  slug              TEXT NOT NULL COLLATE NOCASE,
  title             TEXT NOT NULL,
  description       TEXT,
  enabled           INTEGER NOT NULL DEFAULT 1,
  noindex           INTEGER NOT NULL DEFAULT 1,
  hide_source_url   INTEGER NOT NULL DEFAULT 1,
  title_only        INTEGER NOT NULL DEFAULT 0,
  max_items         INTEGER NOT NULL DEFAULT 50
                    CHECK (max_items BETWEEN 1 AND 500),
  theme             TEXT NOT NULL DEFAULT 'auto'
                    CHECK (theme IN ('auto','light','dark')),
  access_token_hash TEXT,             -- NULL = 公开；非 NULL = 需要认证（Argon2id/bcrypt）
  cache_ttl         INTEGER NOT NULL DEFAULT 60,
  created_at        INTEGER NOT NULL,
  updated_at        INTEGER NOT NULL
);
CREATE UNIQUE INDEX collections_slug_uq ON collections(slug);

CREATE TABLE collection_feeds (
  collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  feed_id       INTEGER NOT NULL REFERENCES feeds(id) ON DELETE CASCADE,
  PRIMARY KEY (collection_id, feed_id)
) WITHOUT ROWID;
CREATE INDEX collection_feeds_feed_idx ON collection_feeds(feed_id);

CREATE TABLE collection_folders (
  collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  folder_id     INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
  PRIMARY KEY (collection_id, folder_id)
) WITHOUT ROWID;
CREATE INDEX collection_folders_folder_idx ON collection_folders(folder_id);

-- GitHub Token 池（只对 GitHub Feed 生效）
CREATE TABLE github_tokens (
  id             INTEGER PRIMARY KEY,
  label          TEXT NOT NULL,
  token_enc      BLOB NOT NULL,
  enabled        INTEGER NOT NULL DEFAULT 1,
  cooldown_until INTEGER,
  remaining      INTEGER,
  reset_at       INTEGER,
  last_used_at   INTEGER,
  last_error     TEXT,
  created_at     INTEGER NOT NULL
);
CREATE INDEX github_tokens_ready_idx
  ON github_tokens(cooldown_until) WHERE enabled = 1;

-- 可选：全文搜索。content='entries' 是 external content 表，必须配触发器。
CREATE VIRTUAL TABLE entries_fts USING fts5(
  title,
  content_text,
  content='entries',
  content_rowid='id',
  tokenize='unicode61 remove_diacritics 2'
);

CREATE TRIGGER entries_ai AFTER INSERT ON entries BEGIN
  INSERT INTO entries_fts(rowid, title, content_text)
  VALUES (new.id, new.title, new.content_text);
END;

CREATE TRIGGER entries_ad AFTER DELETE ON entries BEGIN
  INSERT INTO entries_fts(entries_fts, rowid, title, content_text)
  VALUES ('delete', old.id, old.title, old.content_text);
END;

CREATE TRIGGER entries_au AFTER UPDATE OF title, content_text ON entries BEGIN
  INSERT INTO entries_fts(entries_fts, rowid, title, content_text)
  VALUES ('delete', old.id, old.title, old.content_text);
  INSERT INTO entries_fts(rowid, title, content_text)
  VALUES (new.id, new.title, new.content_text);
END;
```

迁移用 `PRAGMA user_version`；不要引第三方 migration 框架。如果 MVP 不做搜索，`entries_fts` 和三个触发器整段都不要建，省掉写放大。

### 2.4 索引与分页

常用查询：全部时间线用 `entries_timeline_idx`；某 Feed 时间线用 `entries_feed_timeline_idx`；未读数用 `entries_unread_idx`；星标用 `entries_starred_idx`；保留清理用 `entries_retention_idx`；按 URL 查重用 `entries_url_idx`；到期待抓用 `feeds_due_idx`。

分页用 keyset，不要 `OFFSET`：

```sql
SELECT id, title, published_at, first_seen_at
FROM entries
WHERE deleted_at IS NULL
  AND (COALESCE(published_at, first_seen_at), id) < (?, ?)
ORDER BY COALESCE(published_at, first_seen_at) DESC, id DESC
LIMIT 30;
```

SQLite 3.15+ 支持 row value；老版本改成两个条件的 OR。`OFFSET` 在大量插入时会跳页/重复。

### 2.5 保留策略与清理

默认：已读保留 60 天，未读保留 180 天，星标永久（与 Miniflux 对齐）。每天低峰期跑，每批 1000 条，`BEGIN IMMEDIATE`；先写 `entry_tombstones`，再删 `entries`；软删除保留 30 天供撤销，之后硬删；不要每晚 `VACUUM`，用 `PRAGMA incremental_vacuum(1000)` 每周跑一次；备份用 `VACUUM INTO '/backup/nanorss-YYYYMMDD.db'`，不要直接拷贝正在写的 WAL 文件。[SQLite VACUUM](https://www.sqlite.org/lang_vacuum.html)

注意：清理会删掉公开集合里的旧条目。如果某个集合需要长期存档，应该显式“钉住”或单独保留；MVP 先不做钉住，文档写清楚。

### 2.6 过滤规则（后置但先留位）

`feeds.filter_rules_json` 存简单数组，例如：

```json
[
  {"action":"drop","field":"title","op":"contains","value":"sponsored"},
  {"action":"mark_read","field":"url","op":"contains","value":"/promo/"}
]
```

`drop` 直接不入库；`mark_read` 入库时 `read_at=now`；`tag` 给条目加标签。不要做可视化规则编辑器、正则回溯保护、规则优先级链；MVP 只需要“标题/URL 包含关键词就丢弃”。正则很容易写出 ReDoS，留给高级模式并加超时/长度限制。

### 2.7 与 Miniflux 的对照

Miniflux v2 是 **PostgreSQL**，不是 SQLite；schema 只能借思路，不能照搬。[Miniflux 源码](https://github.com/miniflux/v2)、[迁移文件](https://github.com/miniflux/v2/blob/main/internal/database/migrations.go)

值得借：`next_check_at`、`etag`、`last_modified`、`error_count`；`entries(feed_id, hash)` 唯一约束；`changed_at` 用于同步；`hide_globally`；“清理时用 tombstone”。

不要借：多用户表结构、PostgreSQL 特有类型、复杂集成表；它的“一个 Feed 一个 category”也不必照抄。

---

## 三、OPML 导入导出

### 导出

```xml
<?xml version="1.0" encoding="UTF-8"?>
<opml version="2.0">
  <head><title>NanoRSS subscriptions</title></head>
  <body>
    <outline text="Tech" title="Tech">
      <outline type="rss" text="Example" title="Example"
               xmlUrl="https://example.com/feed.xml"
               htmlUrl="https://example.com/"
               category="/Tech"/>
    </outline>
    <outline type="rss" text="Unfiled" title="Unfiled"
             xmlUrl="https://example.org/rss" htmlUrl="https://example.org/"/>
  </body>
</opml>
```

OPML 2.0 的订阅 outline 需要 `type`、`text`、`xmlUrl`；`category` 是逗号分隔的斜杠路径字符串，例如 `/Boston/Weather,/US/Weather`。[OPML 2.0](https://2005.opml.org/spec2.html)

建议：文件夹用嵌套 outline，同时给 Feed 加 `category="/Folder"`，兼容只读 `category` 的客户端；一个 Feed 只属于一个文件夹，只输出一个路径；`htmlUrl` 用 `site_url`，没有就省略；导出文件保留原 `feed_url`（私有 Feed 的 Token 不能剥），但 UI 提示“文件含敏感订阅地址”。

### 导入

1. 限制文件 10 MiB、5000 个 outline、深度 20。
2. 递归遍历 `<body>`；有 `xmlUrl` 的是 Feed，没有的是文件夹。
3. 文件夹路径 = 最近的非 Feed 祖先 outline 的 `text`/`title`。
4. URL 去重：规范化 scheme/host、去 fragment；重复的保留第一个。
5. 缺失 `text` 用 `title`，再缺用 URL host；只接受 `http`/`https`。
6. 导入不阻塞请求：先写 DB，再把抓取任务加 jitter 分散到 10 分钟。
7. 返回统计：新增、已存在、跳过、错误。

分类映射：

- **MVP 一级文件夹**：嵌套路径取最后一段作为文件夹名；完整路径存 `feeds.opml_category`，方便以后升级多级。
- **多级文件夹**：schema 有 `parent_id`，但 UI 和导入器先不做；如果导入的 OPML 普遍多级，再开。
- `category` 属性：嵌套和 `category` 同时存在时优先嵌套；否则取 `category` 的第一个路径。
- 多对多：**不做**。一个 Feed 多个文件夹会让删除、移动、OPML 去重都变复杂；用标签解决“多归类”需求更合适。

### 公开 OPML

`/p/{slug}.opml` 输出集合成员的订阅列表。

**硬冲突：** 如果集合开了 `hide_source_url`，OPML 就没有 `xmlUrl` 可输出。处理方式只有两种：该集合禁用 OPML（返回 404 或提示“不提供 OPML”），或者忽略 `hide_source_url` 输出真实 URL（等于泄露）。建议选前者，并在后台 UI 明确提示。

---

## 四、公开展示：Collection 概念

### 概念模型

`Collection` 是“我明确选择要公开的一组 Feed/文件夹 + 展示设置”，不是“整个账号的只读镜像”。

成员来源：显式选择若干 Feed；选择若干文件夹（含子文件夹，如果启用多级）；两者取并集。

条目选择：只取成员 Feed 的非删除条目；按 `COALESCE(published_at, first_seen_at)` 倒序；取 `max_items` 条；**不暴露读/星标状态**；跨 Feed 相同 canonical URL 可选去重，MVP 不去重。

输出：

| 路径 | 格式 | Content-Type |
|---|---|---|
| `/p/{slug}` | HTML | `text/html; charset=utf-8` |
| `/p/{slug}.xml` | RSS 2.0 | `application/rss+xml; charset=utf-8` |
| `/p/{slug}.atom` | Atom 1.0 | `application/atom+xml; charset=utf-8` |
| `/p/{slug}.json` | JSON Feed 1.1 | `application/feed+json; charset=utf-8` |
| `/p/{slug}.opml` | OPML 2.0 | `text/x-opml; charset=utf-8` |

HTML 里用 `<link rel="alternate" type="application/rss+xml" ...>` 等做自动发现。

### slug 与缓存

- 默认 128-bit 随机，base32/base64url 编码，约 22–26 字符；不可枚举。
- 允许自定义 `[a-z0-9-]{3,64}`，保留字（`admin`、`api`、`p`、`static` 等）禁用。
- slug 大小写不敏感，避免 `/P/Foo` 和 `/p/foo` 两份缓存。
- `ETag`：对 `(collection 设置, max(entry.id), max(entry.first_seen_at), count)` 做 SHA-256。
- `Last-Modified`：成员条目最大的 `first_seen_at`。
- 支持 `If-None-Match` / `If-Modified-Since`，命中返回 304。
- `Cache-Control: public, max-age=60, stale-while-revalidate=300`；私有集合用 `private, no-store`。
- 进程内 LRU 缓存渲染结果；缓存 key 用 `collections.updated_at` + 成员条目最大 ID，写操作使其失效。单用户不需要 Redis。

查询成员 Feed（含文件夹子树）：

```sql
WITH RECURSIVE folder_tree(id) AS (
  SELECT folder_id FROM collection_folders WHERE collection_id = ?
  UNION ALL
  SELECT f.id FROM folders f JOIN folder_tree ft ON f.parent_id = ft.id
),
member_feeds(id) AS (
  SELECT feed_id FROM collection_feeds WHERE collection_id = ?
  UNION
  SELECT f.id FROM feeds f JOIN folder_tree ft ON f.folder_id = ft.id
)
SELECT e.*
FROM entries e
JOIN member_feeds m ON m.id = e.feed_id
WHERE e.deleted_at IS NULL
ORDER BY COALESCE(e.published_at, e.first_seen_at) DESC, e.id DESC
LIMIT ?;
```

### 隐私开关：说清楚它们“不是”什么

| 开关 | 实际作用 | 不能做什么 |
|---|---|---|
| `noindex` | 加 `<meta name="robots" content="noindex">` + `X-Robots-Tag` | 不能阻止人访问；不是访问控制 |
| 随机 slug | 降低被枚举/猜测的概率 | 不能防止 URL 被转发、日志泄露、截图 |
| `hide_source_url` | 隐藏 Feed URL / OPML 里的 `xmlUrl` | 文章链接仍会暴露站点域名；不能隐藏内容本身 |
| `title_only` | 不输出正文/摘要 | 标题仍然泄露；不是“只读权限” |
| `access_token_hash` | 需要认证才能看（存 Argon2id/bcrypt 哈希） | 需要额外的登录/Token 流程；Feed 阅读器未必支持 |

Google 的 `noindex` 文档说得很清楚：它是抓取/索引指令，不是安全边界。[Google robots meta](https://developers.google.com/search/docs/crawling-indexing/robots-meta-tag)

真正的私密：

- 匿名请求返回 **404**，不是 403。
- 用 session cookie 或 HTTP Basic；给阅读器用，Basic 的兼容性比 cookie 好。
- 不要用 `?token=` 放在 URL 里：会进访问日志、Referer、浏览器历史。非要用，至少 `Referrer-Policy: no-referrer` 并短期轮换。
- 公开页统一 `Referrer-Policy: no-referrer`，避免把集合 URL 泄露给文章站点。
- 公开输出永远不包含：读/星标状态、其他集合、管理员信息、Token、内部自增 ID。

### RSS / Atom / JSON Feed 的正确性

RSS 2.0：channel 必须有 `title`、`link`、`description`；item 的 `guid` 用 `isPermaLink="false"`，值用稳定内部 ID（如 `nanorss:entry:123`）；`pubDate` 用 RFC 822；正文做 XML 转义或 CDATA，CDATA 里的 `]]>` 要拆开。[RSS 2.0](https://www.rssboard.org/rss-specification)

Atom 1.0：feed 必须有 `id`、`title`、`updated`；entry 必须有 `id`、`title`、`updated`；feed 级 `author` 要提供（除非每个 entry 都有 author）；`id` 用 `tag:nanorss,2026:collection/{id}` / `tag:nanorss,2026:entry/{id}`；entry 没正文时必须有 `link rel="alternate"`。[RFC 4287](https://www.rfc-editor.org/rfc/rfc4287.html)

JSON Feed 1.1：顶层 `version` 必须是 `https://jsonfeed.org/version/1.1`，`title` 必填，`items` 必填；每个 item 必须有 `id`，且至少有 `content_html` 或 `content_text`；`feed_url`、`home_page_url` 建议有；`date_published` 用 RFC 3339；Content-Type 用 `application/feed+json`。[JSON Feed 1.1](https://www.jsonfeed.org/version/1.1/)

### SEO 与主题

默认 `noindex=1`。公开集合是“给知道链接的人看”，不是“求搜索引擎收录”。用户显式打开索引后，才输出 canonical、meta description、OG/Twitter 卡。`robots.txt` 不要全站 disallow `/p/`，用每集合的 meta/header 控制；不做 sitemap（MVP）。

主题：一套响应式主题，CSS 变量控制颜色，`theme=auto|light|dark`；不加载外部字体/CDN；图片 `loading="lazy"`、`decoding="async"`、`max-width:100%`；自定义 CSS 后置，若开放必须去掉 `url()`、`@import`，否则访问者 IP 会被第三方追踪。

公开页最小结构：

```html
<!doctype html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta name="robots" content="noindex, nofollow">
  <title>Collection Title · NanoRSS</title>
  <link rel="alternate" type="application/rss+xml" href="/p/slug.xml">
  <link rel="alternate" type="application/atom+xml" href="/p/slug.atom">
  <link rel="alternate" type="application/feed+json" href="/p/slug.json">
</head>
<body>
  <main>
    <h1>Collection Title</h1>
    <ol>
      <li><a href="https://source.example/article">Title</a>
          <time datetime="2026-11-30T00:00:00Z">2026-11-30</time></li>
    </ol>
  </main>
</body>
</html>
```

服务端渲染，不依赖 JS；暗色用 `prefers-color-scheme` 即可。

---

## 五、客户端生态与 API 兼容

### 支持矩阵

| 客户端 | 平台 | GReader/FreshRSS | Fever | 原生 Miniflux | Feedbin | 备注 |
|---|---|---:|---:|---:|---:|---|
| Reeder Classic | iOS/macOS | ✅ | ✅* | ❌ | ✅ | 新版 Reeder 不再支持第三方同步 |
| NetNewsWire | iOS/macOS | ✅ | ❌ | ✅ Mac beta | ✅ | 7.4b1 Mac beta 新增原生 Miniflux；iOS 未发布 |
| ReadYou | Android | ✅ | ✅ | ⚠️ PR 开放中 | ❌ | 当前可通过 GReader 接 Miniflux |
| Fluent Reader | Win/macOS/Linux | ✅ | ✅ | 通过 GReader/Fever | ✅ | 官方 wiki 列了三种 |
| FeedMe | Android | ✅ | ✅ | 通过 GReader/Fever | ❌ | 也支持 TT-RSS |
| Capy Reader | Android | ✅ | ❌ | ✅ | ✅ | 原生 Miniflux 较新 |

说明：

- “✅”表示官方文档/仓库声明支持该协议，**不代表已对 NanoRSS 做过真机测试**。
- FreshRSS 官方 README 的兼容表把上述六款都列为 `GReader`；它标的是协议，不是逐功能认证。[FreshRSS README](https://github.com/FreshRSS/FreshRSS/blob/edge/README.md#apis--native-apps)
- Reeder 新版只支持 iCloud 和直接订阅；要兼容 Reeder 只能用 **Reeder Classic**。[Reeder Classic](https://reederapp.com/classic/)、[Reeder 帮助](https://reederapp.com/help/)
- NetNewsWire 7.4b1（Mac beta，2026-11-28 发布）新增原生 Miniflux 同步，走 Miniflux REST `/v1/`，最低 Miniflux 2.0.49；iOS 最新仍是 7.3.1，不要把 Mac beta 说成 iOS 功能。[Release](https://github.com/Ranchero-Software/NetNewsWire/releases/tag/mac-7.4b1)、[实现](https://github.com/Ranchero-Software/NetNewsWire/blob/main/Modules/Account/Sources/Account/Miniflux/MinifluxAPICaller.swift)
- ReadYou 的原生 Miniflux provider PR #1316（2026-08 创建）仍开放；当前可通过 Google Reader 接 Miniflux。[ReadYou](https://github.com/ReadYouApp/ReadYou)、[PR #1316](https://github.com/ReadYouApp/ReadYou/pull/1316)、[Miniflux Apps](https://miniflux.app/docs/apps.html)
- Capy Reader 官方 FAQ 列出 Feedbin、FreshRSS、Miniflux、任意 GReader 后端；原生 Miniflux 版本号以官方发布为准（未逐一核对）。[Capy FAQ](https://capyreader.com/faq)、[Capy GitHub](https://github.com/jocmp/capyreader)
- Reeder Classic 官方列的是 FreshRSS，不是 Miniflux；Miniflux 文档声称 Reeder Classic ≥5 可通过其 GReader API 连接，但 Reeder 官方页面没有 Miniflux 条目。**未实测**。
- Reeder Classic 的 Fever 支持标 `*`：Miniflux/Fever 兼容列表提到 Reeder Classic，但 Reeder 官方只列 FreshRSS；以真机测试为准。
- Reeder Classic 官方页面仍列 Pocket，但 Pocket 已于 2025-07-08 停止服务，该条目是过期信息，不影响 FreshRSS/GReader 判断。[Pocket 公告](https://getpocket.com/)

### Google Reader API（GReader）：P0

为什么是 P0：一款协议覆盖上表六款客户端。FreshRSS 的兼容层被大量客户端当成“事实标准”，Miniflux 也实现了 GReader 子集。

实现形态：

- 同时挂载两种路径：`/reader/api/0/...`（Miniflux 风格）和 `/api/greader.php/reader/api/0/...`（FreshRSS 风格）。Miniflux 本身只挂前者；FreshRSS 用后者。NanoRSS 两种都支持，客户端填哪个都能用。
- `POST /accounts/ClientLogin`，表单 `Email`/`Passwd`，返回 `SID`、`LSID`、`Auth`（可支持 `output=json`）。
- GET 用 `Authorization: GoogleLogin auth=<Auth>`；scheme 必须是 `GoogleLogin`，字段必须是 `auth`。
- POST 用表单 `T=<token>`；Miniflux 的实现不接受 POST 的 `Authorization` 头。
- `GET /reader/api/0/token` 取写操作 token；Miniflux 里它和 auth token 是同一个值。
- 多用户？MVP 单用户，`Email` 可以固定为 `admin` 或配置值。

必须实现的端点（最小集）：

| 端点 | 用途 |
|---|---|
| `user-info` | 客户端登录校验 |
| `subscription/list?output=json` | Feed + 文件夹列表 |
| `subscription/edit` | 订阅/退订/移动文件夹 |
| `subscription/quickadd` | 按 URL 订阅 |
| `tag/list` | 标签/文件夹列表 |
| `unread-count` | 未读数 |
| `stream/items/ids` | 取条目 ID（分页、按状态过滤） |
| `stream/items/contents` | 按 ID 取条目内容 |
| `stream/contents` | 部分客户端直接取内容流 |
| `edit-tag` | 标记已读/星标 |
| `mark-all-as-read` | 全部已读 |

兼容性坑：

- Feed ID 常用 `feed/<url>`；条目 ID 常用 `tag:google.com,2005:reader/item/<hex>` 或长整数。客户端对格式很敏感，最好按 Miniflux/FreshRSS 的实际响应逐项对齐。
- 时间戳常用**微秒**；DB 存秒，API 边界转换。
- 未知端点返回 `200 []` 比返回 404 更不容易弄崩客户端（Miniflux 的做法）；但已知端点出错要返回明确错误。
- Miniflux 的失败响应：HTTP 401、`X-Reader-Google-Bad-Token: true`、`text/plain`、body `Unauthorized`；`ClientLogin` 失败则是 JSON 401。客户端会看这些细节。
- `subscription/list` 里的 `categories` 要有 `id`/`label`；一个 Feed 一个 category。
- `ac=subscribe` 在 Miniflux 里期望 `feed/<绝对 Feed URL>`，但读取响应里 Feed 又用数字 ID；这种不一致要按客户端实际行为处理。
- 写操作的 `T` token 要校验，否则客户端会以为标记已读失败。

参考：[Miniflux GReader 实现说明](https://github.com/miniflux/v2/blob/main/internal/googlereader/README.md)、[FreshRSS GReader 文档](https://github.com/FreshRSS/FreshRSS/blob/edge/docs/en/developers/06_GoogleReader_API.md)。

成本判断：**高**。不是协议复杂，而是客户端各自实现了一个“方言”，要用真机/真客户端回归。建议 2–4 人周（含测试），不要按“写几个 endpoint”估。

### Fever API：P1

形态：单端点 `/fever/?api`；`api_key = md5(email + ":" + password)`；POST 表单 `api=1&api_key=...`；返回 JSON `api_version`、`auth`、`feeds`、`groups`、`items`、`unread`、`saved`；读用 query flags `?read=1`、`?saved=1`；写用 POST `mark=item&as=read|saved|unread|unsaved`；每页 50 条；`max_id`/`since_id` 分页；beta 规范不支持添加/编辑/删除 Feed。

参考：[Fever API 规范镜像](https://github.com/bazqux/bazqux-api/blob/master/FeverAPI.md)、[Miniflux Fever 文档](https://miniflux.app/docs/fever.html)、[FreshRSS Fever 文档](https://github.com/FreshRSS/FreshRSS/blob/edge/docs/en/developers/06_Fever_API.md)。

背景：Fever 服务本身已于 2016 年停止，原 `feedafever.com/api` 文档已下线；现在做 Fever 兼容是为了客户端，不是为了对接 Fever 服务。

成本判断：**低**，约 3–5 人日。但它能力弱：50 条分页、无 Feed 管理、notes 语义各家不同。只作为“客户端死活连不上 GReader”的兜底。

### Miniflux REST：P2

形态：`X-Auth-Token: <token>`，也支持 Basic；`/v1/me`、`/v1/feeds`、`/v1/categories`、`/v1/entries`、`/v1/feeds/counters`、`/v1/opml`、`/v1/feeds/refresh`；`/v1/entries/{id}/read`、`/v1/entries/{id}/bookmark` 等状态端点。[Miniflux API](https://miniflux.app/docs/api.html)

成本判断：**中**，约 1–2 人周。适合在“Capy/NetNewsWire 原生 Miniflux 用户明确提出需求”时再做；不要因为 API 好看就先做。

### Feedbin：P3，不做

Feedbin 是托管服务，API 面大（feeds/entries/tags/starred/unread/OPML/推送），客户端把它当“Feedbin 云”而不是通用协议。单用户自托管做它，投入产出比最差。除非有明确用户愿意为此付费/贡献，否则不做。

### API 优先级

| 优先级 | API | 覆盖 | 成本 | 什么时候做 | 主要风险 |
|---|---|---|---|---|---|
| P0 | GReader/FreshRSS 子集 | 六款中的六款 | 高 | 首发需要客户端就进 MVP；否则 M3 | 客户端方言、ID/时间戳、写 token |
| P1 | Fever | 四款左右 | 低 | GReader 稳定后 | 能力弱、md5 密码、50 条分页 |
| P2 | Miniflux REST | 原生 Miniflux 客户端 | 中 | 有明确需求 | 维护第二套语义 |
| P3 | Feedbin | 三款左右 | 高 | 不做 | 面大、托管假设 |

**不要三个一起上。** 每多一套 API，就多一套认证、分页、错误语义、回归测试和文档；单用户项目最容易死在这里。

---

## 六、前端体验

### 布局

桌面三栏（文件夹/Feed 列表 | 条目列表 | 阅读区）；平板两栏；手机单栏，列表 → 阅读页，带返回。URL 要能表达状态：`/f/{feed}`、`/c/{folder}`、`/starred`、`/search?q=`、`/entry/{id}`。读/星标用乐观更新，失败回滚；未读数按 Feed/文件夹汇总，缓存 5–10 秒。

### 键盘快捷键

| 键 | 动作 |
|---|---|
| `j` / `k` | 下一条 / 上一条 |
| `o` / `Enter` | 打开条目 |
| `v` | 打开原文 |
| `m` | 切换已读/未读 |
| `s` | 星标 |
| `r` | 刷新当前 Feed/分类 |
| `/` | 搜索 |
| `?` | 快捷键帮助 |
| `Esc` | 关闭阅读区/弹窗 |
| `Shift+A` | 全部标为已读（需确认） |

规则：焦点在 `input`/`textarea`/`contenteditable`/弹窗时，单键快捷键必须失效；提供“关闭单键快捷键”开关；WCAG 2.1.4 要求单字符快捷键可关闭、可重映射，或只在获得焦点时生效。[WCAG](https://www.w3.org/WAI/WCAG22/Understanding/character-key-shortcuts.html) 不要抢浏览器快捷键；动作后用 `aria-live` 播报。

冲突说明：FreshRSS 用 `m` 做“加载更多”，Miniflux 用 `s` 做“保存”、`f` 做星标；没有统一标准。NanoRSS 自己定义一套，并在 `?` 里写清楚即可。

参考：[Miniflux 快捷键](https://miniflux.app/docs/keyboard_shortcuts.html)、[FreshRSS 默认配置](https://github.com/FreshRSS/FreshRSS/blob/edge/config-user.default.php)。

### 分页

每页 20–30 条；用 `(published_at, id)` keyset，不用 `OFFSET`；默认“加载更多”按钮，无限滚动作为可选且必须保留按钮兜底。无限滚动的问题：键盘用户到不了底、无法回找、屏幕阅读器不知道加载了什么、URL 不能分享位置。[NN/g](https://www.nngroup.com/articles/infinite-scrolling-tips/) 列表只渲染标题/摘要/时间/来源；大于 500 条再考虑虚拟列表。

### PWA 与离线

MVP：加 `manifest.webmanifest`（`name`、`short_name`、`start_url`、`display=standalone`、`theme_color`、`background_color`、192/512 图标）；HTTPS 是安装前提（localhost 例外）；不做 Service Worker，页面在线可用即可。[MDN 安装指南](https://developer.mozilla.org/en-US/docs/Web/Progressive_web_apps/Guides/Making_PWAs_installable)

后置离线：App shell 缓存 + 最近 N 条正文存 IndexedDB；读/星标写操作进 outbox，联网后幂等重放；冲突策略服务器时间戳 last-write-wins，删除优先；缓存版本化，`skipWaiting` 要谨慎；推送通知需要 VAPID/推送服务，iOS 限制多，不进 MVP。[web.dev PWA caching](https://web.dev/learn/pwa/caching)

### 暗色与移动端

`color-scheme: light dark`；CSS 变量；`prefers-color-scheme` 跟随系统；三态设置（跟随系统/浅色/深色），存服务端或 localStorage，SSR 时用内联脚本避免闪烁；对比度至少 4.5:1；焦点样式可见；支持 `prefers-reduced-motion`；移动端触控目标 ≥ 44px；底部导航；注意安全区 `env(safe-area-inset-*)`；滑动操作可选，不要和系统返回手势冲突；代码块横向滚动，图片最大宽度 100%。[MDN color-scheme](https://developer.mozilla.org/en-US/docs/Web/CSS/Reference/Properties/color-scheme)

---

## 七、对 NanoRSS 的具体建议

### MVP 范围

| 模块 | 必做 | 可后置 | 明确不做 |
|---|---|---|---|
| 抓取 | 条件请求、429/503 退避、按域限速、去重、错误暂停、SOCKS5、GitHub Token 池 | WebSub、全文抓取、favicon 自动发现、图片代理 | JS 渲染抓取、验证码破解 |
| 数据 | feeds/folders/entries/collections、读/星标、保留策略、FTS 可选 | 标签、过滤规则、多级文件夹、多用户 | 多对多分类、复杂规则引擎 |
| OPML | 导入/导出、一级文件夹映射 | 多级路径保真、扩展属性 | — |
| 公开 | HTML + Atom + RSS + JSON Feed + OPML、slug、缓存、noindex/隐藏 URL/仅标题 | 自定义主题、密码保护、CDN | 公开写入、评论 |
| API | 若首发要客户端：GReader 最小集 | Fever、Miniflux、Feedbin | GraphQL、三套 API 同时上 |
| 前端 | 三栏/单栏、快捷键、暗色、加载更多 | PWA 安装、离线、无限滚动、推送 | 原生 App |

**最小闭环验收标准：**

1. `docker compose up` 后能登录、加 Feed、看到条目。
2. 第二次抓取带 `If-None-Match`/`If-Modified-Since`，304 不重复入库。
3. 429 后按 `Retry-After` 退避，UI 能看到下次重试时间。
4. 同一个 guid 不会重复；删除后不会被旧 Feed 复活。
5. OPML 导出再导入，Feed 和文件夹不丢（一级）。
6. 公开集合能出 HTML/Atom/RSS/JSON Feed，`noindex` 和隐藏 URL 生效。
7. SOCKS5 打开后，抓取走代理；关闭后直连。
8. 两个 GitHub Token 轮换，一个被限流时另一个接管。

### 实施顺序

1. 数据层：schema、迁移、`PRAGMA`、备份脚本。
2. 抓取骨架：HTTP 客户端、SSRF、代理、条件请求、去重、错误模型。
3. 调度器：`next_fetch_at`、自适应间隔、按域限速、退避、暂停。
4. OPML + 文件夹：导入/导出、一级映射。
5. 阅读 UI：列表、阅读区、读/星标、快捷键、暗色、分页。
6. 公开集合：Collection、缓存、四种输出、隐私开关。
7. GReader：登录、订阅、条目、状态、真机回归。
8. 硬化：XSS/SSRF 测试、备份恢复、限流、日志脱敏。

如果首发就要 Reeder/NetNewsWire 可用，把第 7 步提前到第 6 步之前；但不要在第 2 步没稳之前做 API，否则客户端会把抓取 bug 放大成“同步坏了”。

### 关键默认值

| 设置 | 默认 | 可改 |
|---|---:|---|
| 轮询 | 60 分钟 | 是 |
| 最小/最大间隔 | 5 分钟 / 24 小时 | 是 |
| 保留已读/未读 | 60 / 180 天 | 是 |
| 星标保留 | 永久 | 是 |
| 公开集合 `noindex` | 开 | 是 |
| 公开集合隐藏源 URL | 开 | 是 |
| 公开集合仅标题 | 关 | 是 |
| 公开集合条数 | 50 | 是 |
| 公开缓存 | 60 秒 | 是 |
| 单页条数 | 30 | 是 |

### 反直觉建议（泼冷水）

- **“极其小巧”和“全文抓取 + WebSub + 三套 API + 公开展示”是冲突的。** 后三者每一个都能单独把项目做成中型服务。先选两个，别全要。
- **公开展示是最大的范围蔓延和最大的安全风险。** 它把“私有阅读器”变成“发布系统”；默认值必须保守，私密必须认证。
- **客户端兼容不是“实现 API”，是“通过真实客户端”。** 文档说支持，不等于你的 ID 格式、时间戳、错误码能被接受。没有真机回归，GReader 等于没做。
- **SQLite 不是瓶颈。** 几百个 Feed、几十万条目，SQLite 很轻松；真正拖慢的是串行抓取、HTML 清洗、图片和全文抓取。
- **GitHub Token 池不是“多配几个 Token 就完了”。** 它是密钥管理、配额调度、失败隔离、日志脱敏；如果只需要公开仓库，先用 `.atom`，别急着上 Token。
- **自适应轮询省的是请求，不是你的焦虑。** 它一定会在某个时刻漏掉一条突发新闻；手动刷新和“最近活跃加速”必须有。

---

## 八、风险与待决问题

### 主要风险

| 风险 | 概率 | 影响 | 缓解 |
|---|---|---|---|
| Feed HTML 里的 XSS | 高 | 高 | 严格 sanitizer + CSP + 禁止内联脚本 |
| SSRF（Feed/图标/全文 URL） | 中 | 高 | 私网/元数据地址拒绝、重定向复查、DNS 复查 |
| 公开集合泄露隐私 | 高 | 高 | 默认 noindex/隐藏 URL；私密必须认证；匿名 404 |
| GitHub Token 泄露 | 中 | 高 | 加密存储、日志脱敏、最小权限、可撤销 |
| SQLite 写竞争/锁 | 中 | 中 | WAL、busy_timeout、单写者、短事务 |
| 自适应轮询漏更新 | 中 | 中 | 5 分钟下限、手动刷新、活跃加速 |
| 客户端 API 漂移 | 高 | 中 | 真机回归、版本矩阵、未知端点宽容 |
| WebSub 复杂度 | 高 | 低（若不做） | 后置，不进 MVP |
| OPML 往返丢层级 | 中 | 低 | 文档说明；保留 `opml_category` |
| 公开内容版权 | 中 | 中 | 默认摘要/仅标题；全文不自动公开 |
| Docker 权限过大 | 中 | 高 | 非 root、只读根、无 privileged、无 docker.sock |
| 备份不可用 | 中 | 高 | `VACUUM INTO` + 定期恢复演练 |
| Feed 解析 DoS | 中 | 高 | 大小/实体/深度/条目数限制 |
| GitHub rate limit | 高 | 中 | ETag、Token 池、退避、公开 `.atom` 兜底 |

### 待决问题（需要你拍板）

1. **12 个月内是否可能多用户？** 会 → 现在就上 `entry_states`；不会 → 读/星标放 `entries`。
2. **公开集合的威胁模型是什么？** “不想被搜索引擎看到” vs “不想被任何人看到”。前者 noindex 够；后者必须认证。
3. **首发必须支持哪些客户端？** 如果只有 Reeder Classic + NetNewsWire，GReader 必做；如果只做网页，GReader 可以后置。
4. **全文抓取是否进 MVP？** 进 → 预留抓取队列、清洗、版权策略；不进 → 先做“打开原文”。
5. **预计多少个 Feed、多少条目？** 100 个和 5000 个的调度/索引策略不同。
6. **是否有公网域名和 HTTPS 反代？** 有 → WebSub/公开集合可行；没有 → 公开集合只能 LAN/隧道，WebSub 直接放弃。
7. **GitHub 需要哪些 Feed？** 只要 releases → `.atom` 可能够；要 commits/issues/私有仓库 → REST + Token 池。
8. **保留策略默认值是否接受 60/180 天？** 不接受就现在改，别等用户数据上来再清。
9. **MVP 是否要搜索？** 要 → FTS5 从一开始就建；不要 → 先不建虚拟表，省迁移。
10. **能接受哪些依赖许可证？** Readability Apache-2.0、bluemonday BSD-3、SQLite public domain；GReader 兼容代码自己写，别抄 GPL 实现。

### 未核实/可能漂移的信息

- NetNewsWire 原生 Miniflux：Mac 7.4b1 beta 已发布（2026-11-28），但 iOS 版本未发布，后续是否稳定/回滚，**未核实**。
- ReadYou 原生 Miniflux provider：PR #1316 仍开放，是否合并，**未核实**。
- Capy Reader 原生 Miniflux 的具体起始版本（社区资料提到 `2026.01.1189`），**未核实**。
- GitHub `releases.atom` / `commits.atom` 的长期稳定性：它们是网页产品行为，不是 REST API 合同，**未核实**。
- 各客户端对 GReader 的具体方言：本文基于官方文档/源码，未做真机联调。
- WebSub hub 的实际采用率：未测量。
- 所有性能/成本估算：工程判断，不是实测。

---

## 九、主要参考

**标准与规范**

- [RFC 9110 — HTTP Semantics](https://www.rfc-editor.org/rfc/rfc9110.html)
- [RFC 9111 — HTTP Caching](https://www.rfc-editor.org/rfc/rfc9111.html)
- [RFC 5861 — stale-while-revalidate / stale-if-error](https://www.rfc-editor.org/rfc/rfc5861.html)
- [RFC 6585 — 429 Too Many Requests](https://www.rfc-editor.org/rfc/rfc6585.html)
- [RFC 9309 — Robots Exclusion Protocol](https://www.rfc-editor.org/rfc/rfc9309.html)
- [RFC 3986 — URI Generic Syntax](https://www.rfc-editor.org/rfc/rfc3986.html)
- [RFC 4287 — Atom Syndication Format](https://www.rfc-editor.org/rfc/rfc4287.html)
- [RFC 7303 — XML Media Types](https://www.rfc-editor.org/rfc/rfc7303.html)
- [RSS 2.0](https://www.rssboard.org/rss-specification)
- [RSS skipHours/skipDays](https://www.rssboard.org/skip-hours-days)
- [JSON Feed 1.1](https://www.jsonfeed.org/version/1.1/)
- [OPML 2.0](https://2005.opml.org/spec2.html)
- [W3C WebSub](https://www.w3.org/TR/websub/)
- [HTML Standard — link types](https://html.spec.whatwg.org/multipage/links.html)
- [WHATWG Encoding](https://encoding.spec.whatwg.org/)
- [XML Base](https://www.w3.org/TR/xmlbase/)

**SQLite**

- [SQLite FTS5](https://www.sqlite.org/fts5.html)
- [SQLite WAL](https://www.sqlite.org/wal.html)
- [SQLite VACUUM](https://www.sqlite.org/lang_vacuum.html)
- [SQLite JSON1](https://www.sqlite.org/json1.html)

**Miniflux / FreshRSS / Fever**

- [Miniflux v2](https://github.com/miniflux/v2)
- [Miniflux 配置](https://miniflux.app/docs/configuration.html)
- [Miniflux API](https://miniflux.app/docs/api.html)
- [Miniflux Fever](https://miniflux.app/docs/fever.html)
- [Miniflux Apps](https://miniflux.app/docs/apps.html)
- [Miniflux GReader 实现说明](https://github.com/miniflux/v2/blob/main/internal/googlereader/README.md)
- [Miniflux 数据库迁移](https://github.com/miniflux/v2/blob/main/internal/database/migrations.go)
- [Miniflux 2.0.50 发布说明](https://miniflux.app/releases/2.0.50.html)
- [FreshRSS](https://github.com/FreshRSS/FreshRSS)
- [FreshRSS GReader API](https://github.com/FreshRSS/FreshRSS/blob/edge/docs/en/developers/06_GoogleReader_API.md)
- [FreshRSS Fever API](https://github.com/FreshRSS/FreshRSS/blob/edge/docs/en/developers/06_Fever_API.md)
- [FreshRSS OPML](https://github.com/FreshRSS/FreshRSS/blob/edge/docs/en/developers/OPML.md)
- [Fever API 规范镜像](https://github.com/bazqux/bazqux-api/blob/master/FeverAPI.md)

**客户端**

- [Reeder Classic](https://reederapp.com/classic/)
- [Reeder 帮助](https://reederapp.com/help/)
- [NetNewsWire](https://netnewswire.com/)
- [NetNewsWire FAQ](https://netnewswire.com/frequently-asked-questions.html)
- [NetNewsWire 7.4b1 Mac beta](https://github.com/Ranchero-Software/NetNewsWire/releases/tag/mac-7.4b1)
- [NetNewsWire Miniflux 实现](https://github.com/Ranchero-Software/NetNewsWire/blob/main/Modules/Account/Sources/Account/Miniflux/MinifluxAPICaller.swift)
- [ReadYou](https://github.com/ReadYouApp/ReadYou)
- [ReadYou Miniflux PR #1316](https://github.com/ReadYouApp/ReadYou/pull/1316)
- [Fluent Reader 支持的服务](https://github.com/yang991178/fluent-reader/wiki/Support)
- [FeedMe 服务列表](https://github.com/seazon/FeedMe/blob/main/doc/en/rss_services.md)
- [Capy Reader FAQ](https://capyreader.com/faq)
- [Capy Reader GitHub](https://github.com/jocmp/capyreader)

**抓取、前端与 GitHub**

- [Mozilla Readability](https://github.com/mozilla/readability)
- [bluemonday](https://github.com/microcosm-cc/bluemonday)
- [Media Cloud rss-fetcher 配置](https://github.com/mediacloud/rss-fetcher/blob/main/fetcher/config.py)
- [NN/g — Infinite Scrolling](https://www.nngroup.com/articles/infinite-scrolling-tips/)
- [WCAG 2.1.4](https://www.w3.org/WAI/WCAG22/Understanding/character-key-shortcuts.html)
- [MDN — color-scheme](https://developer.mozilla.org/en-US/docs/Web/CSS/Reference/Properties/color-scheme)
- [MDN — Making PWAs installable](https://developer.mozilla.org/en-US/docs/Web/Progressive_web_apps/Guides/Making_PWAs_installable)
- [Google — Robots meta tag](https://developers.google.com/search/docs/crawling-indexing/robots-meta-tag)
- [GitHub REST 认证](https://docs.github.com/en/rest/authentication/authenticating-to-the-rest-api)
- [GitHub REST rate limits](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api)
- [GitHub Releases API](https://docs.github.com/en/rest/releases/releases)
- [Fine-grained PAT 权限](https://docs.github.com/en/rest/authentication/permissions-required-for-fine-grained-personal-access-tokens)

---

**一句话总结：** 先把“抓取正确、去重稳定、失败可解释、公开默认安全”这四件事做扎实；WebSub、全文抓取、三套 API、离线都是后手。NanoRSS 的竞争力是“小而稳”，不是“什么都支持”。

未实测：真实客户端联调、WebSub hub 覆盖率、NetNewsWire iOS 的 Miniflux 支持、GitHub Atom 端点长期稳定性。风险：GReader 客户端方言和公开集合的隐私预期，都可能在上线后才暴露。