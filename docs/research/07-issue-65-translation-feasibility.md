# Issue #65 自动翻译可行性研究

> 日期：2026-12-20  
> 分支：`research/issue-65-translation-feasibility`  
> 基线：`c50d903fa57dda4cb36eeeff0fa7ad074172880c`  
> 状态：只读研究报告，未修改业务源码、数据库迁移、配置或测试（2026-12-20 追加 §11 三层方案）  
> 研究对象：[NanoRSS Issue #65](https://github.com/DejavuMoe/NanoRSS/issues/65) 与 [shinkansen-rss-translator](https://github.com/jimmysu0309/shinkansen-rss-translator)

## 0. 先给结论

> **2026-12-20 修订**：维护者追加了三层方案（OpenCC 简繁转换、免费机器翻译 API、OpenAI / Gemini / Anthropic 兼容的 AI 翻译）。补充研究见 **§11**，其结论覆盖本节和 §6、§8、§9 中与之冲突的部分：首个远端 provider 从 DeepL 改为 Azure Translator F0；放开自定义 base URL，但必须使用独立 SSRF 策略；AI 翻译与 `docs/design.md` §1.2 的非目标“AI”冲突，需要先拍板。

### 0.1 需求可行

Issue #65 的原始需求只有一句话。

> 希望支持设置自动翻译：标题和正文

它在 NanoRSS 现有架构中可实现，核心难点是翻译任务的生命周期、HTML 结构保护、成本控制和密钥安全。网络请求本身不是主要风险。

### 0.2 最佳首版选择

我建议首版采用下面的组合。

| 层 | 首版选择 | 理由 |
|---|---|---|
| 本地零成本 | OpenCC 简繁转换 | 无网络、无密钥、结果确定。它只能解决中文变体转换，不能替代跨语言翻译 |
| 远端机器翻译 | DeepL API | 官方支持 HTML `tag_handling`，服务端 API 形态简单，适合 NanoRSS 的单二进制和代理模型 |
| AI 翻译 | 第二阶段加入 Gemini | 更适合需要风格、术语和上下文控制的场景，但需要更强的分段、输出校验和预算护栏 |
| 不采用 | Google 非官方 `translate.googleapis.com/translate_a/single` | 社区源码已经承认它没有公开文档，可能随时变化，不能作为正式产品唯一后端 |
| 暂缓 | Google Cloud Translation Advanced、Azure Translator、OpenAI | 都可行，但首版的认证、配置或 AI 输出治理成本高于 DeepL。可以作为后续 provider |
| 可选实验 | Ollama 本地模型 | 隐私和长期成本有优势，但需要用户自己承担模型下载、内存、速度和质量问题 |

这个结论有一个前提。产品需要的是“稳定地把标题和正文翻译出来”，而不是首版就提供 AI 风格提示词、模型选择、费用仪表板和多供应商编排。如果目标是高质量台湾繁中或可编辑风格，Gemini 的优先级可以上调，但数据库和任务架构仍应先按 provider 无关的方式设计。

### 0.3 最重要的设计原则

1. 原文永远保留。翻译字段作为旁路结果，不能覆盖 `entries.title` 或 `entries.content_html`。
2. 翻译失败不能让 Feed 抓取失败。抓取、入库和翻译是两个状态机。
3. 只翻译新文章和翻译配置已经过期的文章。304 响应也要继续排空已有的翻译 backlog。
4. 供应商返回的 HTML 仍是不可信输入。必须重新经过 NanoRSS 的 allowlist sanitizer，或者采用“只翻文字节点、原标签回填”的实现。
5. API key 不能进入当前的明文 `settings.value`。必须复用现有 `Keyring` 的 AEAD 封装。
6. 供应商端点必须是内置 allowlist。首版不要开放任意 OpenAI-compatible base URL，否则会引入新的 SSRF 和凭据外带面。
7. 公开 Collection、RSS 输出和管理端阅读器是否使用译文要单独定产品规则。不能默认把管理端的展示选择悄悄传播到公开面。

## 1. 研究边界与没有假装确定的事情

### 已核实

- Issue #65 没有指定目标语言、供应商、是否翻译历史文章、是否改变公开 RSS、是否按订阅配置，也没有给出费用上限。
- NanoRSS 当前是 Rust 单二进制、SQLite、Svelte SPA，已经有条件抓取、HTML 清洗、全文后台队列、单写连接和加密密钥环。
- 社区项目当前快照是 commit `0b94ed6d6c235c978567a2bebb02fdfe8e247504`，其 Shinkansen submodule 固定在 `b969ce05f273579ea844e56696c9cd310f2c5a75`。
- 社区项目的主 README 明确写出 Gemini 和 Google 翻译双引擎、HTML 分段、用量统计、重试和 SQLite 数据模型。
- 社区项目中的 Google 翻译端点源码明确标注为非官方端点。
- 社区项目和 Shinkansen 子模块采用 Elastic License 2.0，NanoRSS 本身采用 Apache-2.0。

### 尚未由需求决定

- 默认目标语言是简体中文、繁体中文、英文，还是跟随用户设置。
- 翻译是全局开关、逐订阅开关，还是两者都支持。
- 默认翻译摘要字段还是正文 HTML，Issue 原文要求的是标题和正文，所以本报告按正文 HTML 处理。
- 自动翻译是否追溯现有文章。
- 译文是否出现在公开 Collection 的 HTML、RSS、Atom 和 JSON Feed 中。
- AI provider 是否需要自定义 prompt、模型、温度、术语表和费用统计。

这些不是实现细节。它们会改变迁移字段、队列行为、隐私边界和 API 形状。首版应明确写入设计文档，不能靠实现者自行猜测。

## 2. NanoRSS 当前源码逐字对齐

### 2.1 原始 Feed 入口已经有安全且稳定的规范化边界

`src/feed/mod.rs:158-252` 当前把每个 Feed 条目转成 `NewEntry`。关键字段如下。

```rust
let mut e = NewEntry {
    dedupe_key,
    url,
    title,
    author: author.map(String::from),
    content_html,
    summary_text,
    enclosures,
    content_hash: [0; 32],
    source_hash: Some(source_hash),
    published_at,
    updated_at,
};
e.content_hash = content_hash(&e);
Converted::New(e)
```

这给翻译功能一个很好的输入边界。翻译不需要重新解析 RSS、XML 或原始编码，只需要消费已经规范化和清洗过的 `title` 与 `content_html`。

### 2.2 HTML 清洗不能被翻译功能绕过

`docs/design.md:420-427` 规定了 HTML allowlist、URL scheme、属性、脚本移除和 1 MiB 上限。`src/feed/mod.rs:210-223` 也明确在入库前生成清洗后的 `content_html` 和 `summary_text`。

这意味着翻译 API 的返回值必须经过第二次边界处理。AI 或机器翻译服务都属于第三方输入，不能因为请求是服务端发出的就直接交给 Svelte 的 `{@html}`。当前 `web/src/reader/Article.svelte:230-239` 会直接渲染服务端字段，因此译文字段一旦进入 API，就必须满足与原文相同的安全合同。

### 2.3 抓取成功后已经有合适的后台扩展点

`src/fetch/mod.rs:396-404` 的成功路径是。

```rust
pub async fn fetch_one(&self, id: i64) -> anyhow::Result<Outcome> {
    let outcome = self.fetch_feed(id).await?;
    if matches!(outcome, Outcome::Updated(_) | Outcome::NotModified) {
        self.icons.push(id);
        self.fulltext_feeds.push(id);
    }
    Ok(outcome)
}
```

`src/fetch/mod.rs:51-57` 已经有图标队列、全文队列和正在处理集合。`src/fetch/fulltext.rs:184-196` 展示了现有后台任务的语义。它在抓取主路径外逐篇处理，并使用并发许可避免大正文和普通 Feed 抓取一起堆积。

翻译可以沿用这个结构，但不能简单复用 `fulltext_feeds`。全文是一次 HTTP 抓取，翻译是可能产生费用、需要按 provider 限流、还要记录失败状态的长任务。应当有独立的 `translation_queue`、`translation_busy` 和 provider 限流器。

### 2.4 单次抓取已经提供了去重和原子写入点

`src/fetch/mod.rs:472-526` 先根据 `(binary version, final URL, body)` 计算 body hash，再解析 Feed，最后通过 `store_parsed` 一次写入。`src/store/entries.rs:120-218` 通过 `content_hash` 判断条目是否 unchanged，更新条目时还会在链接变化时清空全文字段。

翻译不应该进入这次 `upsert` 事务。原因有三个。

1. 远端 API 请求不能占住 SQLite writer 事务。
2. 供应商超时或 429 不能让 Feed 变成抓取失败。
3. 翻译结果到达时，原文可能已经更新、删除或被同一个 ID 复用。

正确顺序是先完成原文入库，再以“条目身份 + 翻译输入版本”提交翻译结果。提交时必须再次验证版本。

### 2.5 数据库目前只保存原文，没有翻译状态

`migrations/0001_init.sql:99-117` 的 `entries` 表当前是。

```sql
CREATE TABLE entries (
  id            INTEGER PRIMARY KEY,
  feed_id       INTEGER NOT NULL REFERENCES feeds(id) ON DELETE CASCADE,
  dedupe_key    TEXT    NOT NULL,
  url           TEXT,
  title         TEXT    NOT NULL,
  author        TEXT,
  content_html  TEXT,
  summary_text  TEXT,
  enclosures    TEXT,
  content_hash  BLOB    NOT NULL,
  published_at  INTEGER,
  updated_at    INTEGER,
  first_seen_at INTEGER NOT NULL,
  sort_at       INTEGER NOT NULL,
  read_at       INTEGER,
  starred_at    INTEGER,
  UNIQUE (feed_id, dedupe_key)
) STRICT;
```

`migrations/0005_fulltext.sql:1-7` 采用了“原文旁边增加 `full_html` 和 `full_at`”的思路。这是翻译最接近的既有模式，但翻译比全文多出 provider、目标语言、配置版本、失败重试和费用语义。

### 2.6 API 和前端当前把原文当成唯一正文

`src/store/reading.rs:150-160` 的 `EntryDetail` 只有 `content_html` 和 `full_html`。`src/store/reading.rs:248-268` 的读取查询也只返回这两个字段。

`src/web/mod.rs:149-152` 只有以下文章路由。

```rust
.route("/entries", get(reading::list_entries))
.route("/entries/{id}", get(reading::get_entry).patch(reading::update_entry))
.route("/entries/{id}/fulltext", post(reading::fetch_fulltext))
```

`web/src/lib/api/types.ts:90-113` 的 `EntrySummary` 与 `EntryDetail` 也没有译文字段。`web/src/reader/Article.svelte:203-239` 直接显示 `entry.title` 和 `detail.content_html`。

因此首版至少要同时触及以下调用链。

| 位置 | 现状 | 翻译功能需要到达的地方 |
|---|---|---|
| Feed 规范化 | `src/feed/mod.rs` 生成原文字段 | 作为翻译输入，不改原文语义 |
| 抓取编排 | `src/fetch/mod.rs` 成功后放入图标和全文队列 | 增加独立翻译队列或统一后台任务接口 |
| 数据库 | `migrations/0001_init.sql` 只有原文 | 新迁移增加译文和状态字段，不能改写旧原文 |
| Store | `src/store/entries.rs` upsert 只处理原文 | 增加版本条件的翻译领取、成功、失败写入 |
| Reader 查询 | `src/store/reading.rs` 返回原文 | 返回原文和译文，或返回明确的显示字段 |
| API | `src/web/reading.rs` 没有翻译操作 | 至少增加状态和手动重试语义 |
| Feed 设置 | `src/store/feeds.rs` 只有 `fulltext` 等配置 | 增加是否自动翻译和必要的目标语言覆盖 |
| 全局设置 | `src/store/settings.rs` 没有 provider | 增加 provider、目标语言、并发和预算的非机密配置 |
| 密钥 | `src/secret.rs` 已有 `Keyring` | 增加 provider key 的加密存取，不把 key 放 JSON settings |
| SPA | `Article.svelte` 只渲染原文 | 明确译文展示、原文切换、加载和失败提示 |
| 公开面 | `src/public` 使用原文投影 | 单独决定是否输出译文，不能由管理端字段自动泄露 |

## 3. 社区项目逐字对齐

### 3.1 它的整体架构和 NanoRSS 的差异

社区 README 在 commit `0b94ed6` 的 `README.md:41-53` 给出的模型是。

```text
RSS 來源 ──▶ 抓取(etag)──▶ 去重(GUID)──▶ HTML 切段 ──▶ 翻譯引擎 ──▶ 回填 ──▶ SQLite
                                                         │
                                                         └─ 記 token 用量
```

它使用 Node 20、Fastify、better-sqlite3、linkedom、node-cron 和 `vendor/shinkansen` 子模块。NanoRSS 使用 Rust、axum、rusqlite、tokio 和已有的 `ammonia` 清洗器。两者的产品思想相近，运行时边界完全不同。

### 3.2 社区的 provider 分派

社区 `src/engine.js:46-51` 直接暴露三个引擎。

```js
export const ENGINES = [
  { id: 'gemini', label: 'Gemini（AI 翻譯，品質最佳，需 API key）' },
  { id: 'google', label: 'Google 翻譯（免費、快，不需 key、品質普通）' },
  { id: 'opencc', label: 'OpenCC 簡轉繁（免費、零失真，僅簡中來源）' },
];
```

`src/engine.js:109-130` 再按 `opts.engine` 分发到 OpenCC、Google 或 Gemini。这个分派思路可以保留，但 NanoRSS 首版应把 provider 集合收窄为正式可维护的实现。不要把社区的 `google` 选项原样带过来，因为它指向非官方端点。

### 3.3 社区将标题和正文合成一次翻译批次

社区 `src/pipeline/translate-entry.js:23-64` 的核心行为是。

```js
const { texts, reassemble } = segmentHtml(entry.contentHtml || '', { mode });
const batch = hasTitle ? [title, ...texts] : texts;
const { translations, usage, hadMismatch } = await translate(batch, opts);
const contentTranslated = reassemble(bodyTranslations);
```

这直接对应 Issue 的“标题和正文”。它减少 API 往返，并让标题和第一段共享一次上下文。但它的 `segmentHtml` 是社区自己维护的一套复杂的占位符协议，不能当作 NanoRSS 可直接复制的普通 helper。

### 3.4 社区的 HTML 保护思路值得采用，代码本身不宜直接搬运

社区 `src/pipeline/html-segmenter.js:1-23` 明确采用下面的策略。

- 按 block 元素分段，保持完整句子上下文。
- inline 元素使用配对占位符。
- 图片、换行、数学公式等原子元素使用不可翻译占位符。
- `translate="no"` 和 `class="notranslate"` 进入跳过逻辑。
- 回填时检查段数，处理缺失、重复、残留和模型幻觉标签。

这些是正确的工程问题清单。NanoRSS 可以复用问题模型，但要在 Rust 中重新设计最小实现，并用当前 allowlist sanitizer 的输出作为输入。直接把社区 JS 代码移植到 Rust 会增加一套新的 HTML 解析和序列化语义，反而容易破坏现有 `content_hash` 稳定性。

### 3.5 社区的 pipeline 处理了很多真实失败，但首版不应全量复制

社区 `src/pipeline/run.js:145-321` 的处理顺序包括。

1. conditional GET 抓取。
2. 只把新条目写成 `pending`。
3. 304 时仍处理旧的 pending backlog。
4. 全文抓取失败先用摘要翻译，之后再补抓。
5. 翻译失败按退避自动重试。
6. 每篇翻译次数保险丝和每日 token 预算。
7. 成功或失败都记录 usage 和日志。

这和 NanoRSS 现有 fetcher 的方向一致，尤其是第 3、5、6 点不应忽略。社区实现的前提是每个条目默认已经进入“翻译产品”，而 NanoRSS 的现有产品是原文阅读器。因此首版只需要移植“翻译 backlog、版本核对、失败隔离和预算护栏”，不需要一次加入日志中心、CSV、模型计价、全部重译界面和逐 feed 运营仪表板。

### 3.6 社区数据库设计能说明需要哪些状态，但不能直接照搬

社区 `src/db/schema.js:41-78` 为 `entries` 增加了。

```sql
title_translated       TEXT,
content_translated     TEXT,
translation_status     TEXT NOT NULL DEFAULT 'pending',
translation_error      TEXT,
translation_retries    INTEGER NOT NULL DEFAULT 0,
translation_failed_at  INTEGER,
tokens_in              INTEGER NOT NULL DEFAULT 0,
tokens_out             INTEGER NOT NULL DEFAULT 0,
translated_at          INTEGER
```

它还单独增加 `usage` 表和 `translation_ledger` 表。NanoRSS 首版应保留 `translation_status`、错误、重试时间、译文时间和输入版本这些核心状态。token 统计只有在加入 AI provider 或用户明确要求费用控制时才值得进入首版 schema。

### 3.7 社区的 API key 存储方式不符合 NanoRSS 的安全基线

社区 README `README.md:97` 与 `README.md:157-162` 写明 Gemini key 由 Web 设置页输入并存入 SQLite。它的 `src/server.js:29-32` 也通过 settings key/value 取 `apiKey`，`src/web/server.js:54-62` 只把它列为敏感键，依旧是应用自己的 JSON settings 存储。

NanoRSS 已经有更高的安全基线。`src/secret.rs:1-6` 规定字段使用 DEK、AEAD 和 AAD 封装，`src/secret.rs:241-273` 提供 `seal` 与 `open_string`。翻译 key 必须走这条路径，不能复制社区的明文 settings 方案。

### 3.8 社区的许可证是独立硬约束

研究快照的根 LICENSE 和 `vendor/shinkansen/LICENSE` 都是 Elastic License 2.0。NanoRSS 根 LICENSE 是 Apache License 2.0，`deny.toml` 的 allow list 也没有 Elastic License 2.0。

因此可以借鉴社区项目公开的架构思想和失败案例，但不能在没有单独许可证审查和授权的情况下把 `vendor/shinkansen`、`html-segmenter.js` 或其他有实质内容的实现复制进 NanoRSS。最安全的路径是使用官方 API 文档重新实现 NanoRSS 自己的 provider 和 HTML 边界。

## 4. 翻译接口对比

以下比较只看 NanoRSS 这个单用户、自托管、服务端后台任务的场景。价格会变化，正式实现时必须在配置页和 provider 文档中再次核对。

### 4.1 远端 provider

| Provider | 类型 | HTML 处理 | 术语和风格 | 认证与运维 | NanoRSS 适配评价 |
|---|---|---|---|---|---|
| DeepL API | 机器翻译 | 官方 `tag_handling=html`，还能排除 `translate="no"` 或 `notranslate` 元素 | glossary、formality 等能力 | 一个 API key，服务端 HTTP API。官方限制页写明总请求大小 128 KiB | **首选**。最少的 HTML 特殊代码，结果较可预测 |
| Google Cloud Translation Advanced | 机器翻译和 Translation LLM | 官方 `translateText` 支持 HTML，保留未翻译标签，并支持 glossary | glossary、NMT、Translation LLM、Adaptive Translation | 需要 Google Cloud 项目、凭据和 region。云平台配置比 DeepL 重 | 可行的第二 provider。适合需要 Google 生态或更广语言覆盖的人 |
| Azure Translator | 机器翻译 | `textType=html` | category 和 dynamic dictionary | Azure 资源、区域和密钥配置较重。官方服务限制为单次最多 50,000 字符 | 可行，但没有足够理由放首版 |
| Gemini API | AI 翻译 | 没有面向 HTML 的专用翻译保证。需要分段、placeholder 或 JSON 结构约束 | system prompt、术语表和风格控制强 | API key 简单，但 RPM、TPM、RPD 按项目和模型变化，输出成本也变化 | **第二阶段**。质量和定制性高，工程护栏也更重 |
| OpenAI Responses API | AI 翻译 | 没有 RSS HTML 专用模式。可用 Structured Outputs 约束 JSON，但仍需处理拒答、截断和 HTML | prompt、模型、JSON schema | API key 简单，token 计费和模型变化需要管理 | 可行的 AI provider，但和 Gemini 处于同一类风险 |
| Google 非官方 translate endpoint | 非官方机器翻译 | 社区通过 URL 参数和分隔符拼接批次 | 无正式 glossary 或 SLA | 不需要 key，端点无正式合同 | **不采用**。只适合个人实验或用户自行承担风险 |

### 4.2 本地 provider

| Provider | 优点 | 主要限制 | 结论 |
|---|---|---|---|
| OpenCC | 完全离线、确定性强、没有密钥和费用 | 只做简繁与词语转换，不做英语、日语等跨语言翻译 | 作为免费特殊 provider 保留 |
| Ollama | 本地 API、可用 JSON Schema、文章不离开主机 | 需要额外服务和模型，内存与速度取决于用户硬件，翻译质量没有统一保证 | 做实验性 provider，不放首版默认 |
| 本地 Argos Translate 等模型 | 不依赖云服务 | 语言包、模型质量、CPU 速度和镜像体积都增加 | 当前项目的极小二进制目标不适合首版加入 |

### 4.3 官方资料支持的事实

- DeepL 官方 HTML 文档说明 `tag_handling=html` 会提取 HTML 中的文字并把译文放回结构，也支持 `translate="no"` 和 `class="notranslate"`。[DeepL HTML translation](https://github.com/DeepL/api-docs/blob/main/docs/translate/translating-html.md)
- DeepL 官方限制页写明总请求大小上限是 128 KiB，HTML 上传也有计划相关限制。[DeepL usage and limits](https://developers.deepl.com/docs/resources/usage-limits)
- Google Cloud 文档说明 Advanced API 支持纯文本或 HTML，只翻译标签之间的文字，并支持 glossary 和 Translation LLM。[Google Cloud translate text](https://docs.cloud.google.com/translate/docs/translate-text)
- Google Cloud 当前价目页列出标准 NMT 每月前 500,000 字符免费，之后按字符计费。Translation LLM 另外按输入和输出字符计费。[Google Cloud Translation pricing](https://cloud.google.com/translate/pricing)
- Azure 官方 API 文档支持 `textType=html`，并且不指定源语言时会自动检测。[Azure Translator Translate](https://learn.microsoft.com/en-us/azure/ai-services/translator/text-translation/reference/v3/translate)
- Gemini 官方文档支持 JSON Schema structured output，但仍要求应用处理拒答、不完整响应和 API 错误。其限流文档按 RPM、TPM 和 RPD 说明配额，并且限制按 project 而非 API key 计算。[Gemini structured outputs](https://ai.google.dev/gemini-api/docs/structured-output)，[Gemini rate limits](https://ai.google.dev/gemini-api/docs/rate-limits)
- OpenAI 官方文档说明 Structured Outputs 约束的是非拒答的完整响应，应用仍须处理拒答、截断和 API 错误。[OpenAI structured outputs](https://developers.openai.com/api/docs/guides/structured-outputs)
- Ollama 官方 API 文档支持本地 `http://localhost:11434/api`、无需 key 的本地请求以及 JSON Schema structured output。[Ollama API introduction](https://docs.ollama.com/api/introduction)，[Ollama structured outputs](https://docs.ollama.com/capabilities/structured-outputs)

## 5. 推荐的最小实现模型

### 5.1 任务模型

建议新增独立 `translation` 模块，并只暴露两个层次。

```text
TranslationInput
  title
  content_html
  target_language
  provider_config

TranslationOutput
  title
  content_html
  usage
  provider_request_id
```

provider 只负责一次受控翻译请求。任务编排器负责选取文章、重试、并发、版本检查和写入。这样 DeepL、Gemini 和 Ollama 不会把各自的 retry 或数据库逻辑散落到 Feed 抓取路径。

### 5.2 推荐的数据库增量

建议新增一个迁移，例如 `0011_translation.sql`。实际开工时要按最终字段命名再定，不应在研究分支直接提交迁移。

#### `feeds` 增加的字段

首版只需要一个逐订阅开关和可选的目标语言覆盖。

```sql
translation_enabled INTEGER NOT NULL DEFAULT 0,
translation_target TEXT
```

provider、默认目标语言、默认并发、预算和是否显示译文属于全局设置。provider API key 单独放加密表，例如。

```sql
CREATE TABLE translation_secrets (
  provider    TEXT PRIMARY KEY,
  secret_enc  BLOB NOT NULL,
  updated_at  INTEGER NOT NULL
) STRICT;
```

`secret_enc` 的 AAD 应绑定 `translation_secrets.secret_enc:<provider>`，并复用 `Keyring::seal`。如果未来需要同一 provider 多个账户，再把 key 改成有整数 ID 的实体表。首版没有这个需求，不应提前做多账户抽象。

#### `entries` 增加的字段

```sql
translation_title       TEXT,
translation_html        TEXT,
translation_status      TEXT NOT NULL DEFAULT 'none'
                         CHECK (translation_status IN ('none','pending','running','done','error')),
translation_error       TEXT,
translation_key         BLOB,
translation_at          INTEGER,
translation_retry_at    INTEGER,
translation_attempts    INTEGER NOT NULL DEFAULT 0
```

`translation_key` 是关键字段。它应由以下内容计算。

```text
hash(binary translation algorithm version,
     title,
     content_html,
     target language,
     provider,
     provider model or glossary revision)
```

不能只复用现有 `content_hash`。现有 `content_hash` 会覆盖作者、链接、附件和更新时间等原文字段变化，直接复用会造成不必要的翻译。也不能只看 `translated_at`，否则切换目标语言、provider 或 prompt 后无法可靠判断旧译文是否过期。

如果将来需要费用或运营报表，再增设独立的 `translation_usage` 表。首版不要把 token 字段塞进 `entries`，因为 DeepL、Google NMT 和 AI provider 的计量单位不同。

### 5.3 任务状态转换

```text
none / done with stale key
  → pending
  → running
  → done

running → error with retry_at
error and retry_at <= now → pending
```

领取任务和完成任务都必须验证文章身份。推荐使用 `entry.id + translation_key + content_hash` 的条件更新。若原文在翻译期间更新，旧结果直接丢弃，文章重新进入 pending。若文章被删除，外键级联清理状态。

抓取成功后的行为建议如下。

1. 原文 transaction 完成后，找到本次新增或内容变化且 `translation_enabled = 1` 的条目。
2. 只把它们标为 pending 并唤醒翻译 worker。
3. 翻译 worker 取一个任务，在数据库外调用 provider。
4. provider 成功后，在 writer transaction 中按文章身份和 key 条件写入译文。
5. provider 失败只更新翻译错误和 retry 时间，不更新 Feed 的 `error_count`。
6. Feed 返回 304 时仍扫描 pending 和 error retry backlog。

### 5.4 HTML 处理方案

首版 DeepL provider 可以优先使用官方 `tag_handling=html`，因为它直接支持 HTML 且比自定义 LLM placeholder 少一层代码。返回结果必须重新走 `sanitize::html`，并限制响应字节数。

需要增加的校验包括。

- 输入 HTML 只能来自已清洗的 `content_html`。
- provider 请求按字符和字节双重限长。DeepL 官方总请求限制是 128 KiB，NanoRSS 还应留出 JSON 和多个段落的额外空间。
- 输出 HTML 必须受现有 allowlist、URL scheme、属性和长度限制约束。
- 输出为空、非 HTML 或结构严重损坏时保留原文并进入 error，不把空译文标成 done。
- title 作为纯文本字段处理，绝不把 provider 的 HTML 解释到标题中。
- `pre`、`code`、URL、图片地址和 enclosure 地址默认不翻译。
- 译文不能改变文章链接、图片地址、附件地址和阅读状态。

Gemini 或 OpenAI provider 不能直接把整段原 HTML 交给模型后相信 JSON schema。它们应使用 text-node 或 block placeholder 分段，只把文字送出，原标签和属性由本地回填。这个方向借鉴社区 `html-segmenter.js` 的问题清单，但实现必须独立重写并测试。

### 5.5 Reader API 和 UI

首版建议 `EntryDetail` 同时返回原文和译文状态。

```json
{
  "title": "source title",
  "content_html": "<p>source</p>",
  "translation_title": "translated title",
  "translation_html": "<p>translated</p>",
  "translation_status": "done",
  "translation_error": null
}
```

SPA 不应让服务端返回一个不可见的“最终标题”，因为用户需要知道当前看到的内容是原文还是译文。建议在文章工具栏提供一个原文 / 译文切换，并在译文缺失时显示原文。首版可以默认显示译文，但必须保留原文切换和失败原因。

管理端 API 可以先复用 `GET /entries/{id}` 返回状态。手动重试可以使用 `POST /entries/{id}/translation`。它应只触发任务，不同步等待远端 API，返回 `202 Accepted`。批量重译和全部重译留到有预算护栏以后再做。

### 5.6 公开输出必须单独拍板

当前 `src/public` 的设计目标是受控投影，并且公开内容的安全规则比管理端更严格。建议首版默认保持公开 Collection、RSS、Atom 和 JSON Feed 输出原文。

如果产品确实要求公开译文，应新增 Collection 级显式选项，并在公开查询中选择译文字段。不能因为管理端开启了自动翻译，就把译文自动暴露到公开地址。翻译服务把文章内容发送给第三方 provider，这本身也是隐私和数据出境决定。

## 6. 首版推荐范围和明确跳过项

### 建议做

1. 全局设置远端 provider、API key、默认目标语言。
2. 每个 Feed 一个自动翻译开关，可选目标语言覆盖。
3. OpenCC 本地 provider，供简繁转换使用。
4. DeepL provider，支持标题和正文 HTML。
5. 独立翻译 worker，具有并发上限、超时、429 退避和失败状态。
6. 原文和译文并存，Reader 可切换。
7. 版本 key 防止旧翻译覆盖新文章。
8. 只读测试和集成测试覆盖迁移、重复任务、文章更新竞态、HTML 安全和 provider 失败。

### 明确跳过

- 不复制 Shinkansen vendor 代码。
- 不使用 Google 非官方 endpoint 作为正式 provider。
- 不支持任意自定义 base URL。
- 不首版加入多账户 provider key。
- 不首版加入费用仪表板和 CSV。
- 不首版加入全部历史文章自动重译。
- 不首版把译文写入原文列。
- 不首版自动改变公开 Collection 输出。
- 不首版让翻译 API 请求复用 Feed 的任意用户 URL。

## 7. 预计改动面和风险

### 预计必须修改的文件范围

正式实施时，最小完整改动大致会覆盖以下区域。

| 区域 | 预计文件 |
|---|---|
| 数据库 | `migrations/0011_translation.sql`、`src/store/migrate.rs` 测试 |
| 业务模型 | `src/store/entries.rs`、`src/store/feeds.rs`、`src/store/settings.rs` |
| provider | 新增 `src/translate/`，复用 `safehttp` 和现有 reqwest |
| 任务编排 | `src/fetch/mod.rs` 或独立后台模块 |
| 密钥 | `src/secret.rs` 的调用方、provider secret store |
| API | `src/web/reading.rs`、`src/web/feeds.rs`、`src/web/admin.rs`、`src/web/mod.rs` |
| 前端 | `web/src/lib/api/types.ts`、`web/src/reader/Article.svelte`、订阅设置和通用设置 |
| 公开面 | 只有产品决定输出译文时才修改 `src/public/` |
| 文档 | `docs/design.md`、`docs/testing.md`、可能的 README 双语说明 |

### 最高风险

| 风险 | 影响 | 应对 |
|---|---|---|
| 翻译结果覆盖新文章 | 错误正文或错语言写入正确文章 | 版本 key、条件 UPDATE、删除和 ID 复用测试 |
| HTML 被模型改坏 | XSS、坏链接、图片丢失 | provider 输出重新清洗，AI 用本地标签回填 |
| 费用失控 | API 账单增加，重试循环烧钱 | 逐 Feed 开关、每日预算、单篇重试上限、翻译 key、防重复领取 |
| provider 限流 | backlog 越积越多 | 每 provider semaphore、Retry-After、指数退避、状态可见 |
| API key 泄露 | 第三方账号被盗用 | Keyring AEAD、日志脱敏、API 不回显、错误只存摘要 |
| provider 不可达 | 文章一直没有译文 | 原文永远可读，翻译是 optional enhancement |
| 公开面误暴露译文 | 用户未意识到内容发送或公开 | Collection 级显式选择，首版默认原文 |
| 社区代码许可证 | 发行和合规风险 | 只借鉴设计，独立重写，正式合并前跑 cargo-deny 和许可证审查 |

## 8. 推荐实施顺序

### Phase 0 先把产品决策补齐

- 目标语言和默认值。
- 自动翻译的全局与逐 Feed 关系。
- 是否翻译历史文章。
- Reader 是否默认显示译文。
- 公开输出是否允许译文。
- 每日费用或字符上限。
- 是否接受文章内容发送到第三方。

### Phase 1 做安全的本地闭环

- 迁移字段和 Store 状态。
- Fake provider 测试。
- 独立 worker、版本条件写入和失败重试。
- Reader 返回原文和译文状态。
- OpenCC provider。
- 不接真实外网 API，先证明数据库和竞态正确。

### Phase 2 接入 DeepL

- 通过现有 `SafeHttp` 发固定 host 的请求。
- 复用 Feed 的全局代理选择，或者明确 provider 使用全局网络设置。
- `tag_handling=html`、字符限制和输出 sanitizer。
- 429、413、456、5xx、超时和无效响应测试。
- API key 使用 Keyring，测试日志和错误不泄露 key。

### Phase 3 评估 Gemini

- 先用独立 provider 实验，不改变 DeepL 的默认行为。
- 以相同文章集比较漏译、链接破坏、格式破坏、术语一致性、延迟和成本。
- 只有当质量收益能抵消 placeholder、重试和费用复杂度时，才加入正式 UI 选项。

## 9. 最终建议

Issue #65 值得做，但不值得把 NanoRSS 改造成一个完整翻译运营平台。最稳的路线是保留 NanoRSS 现有的原文阅读器边界，增加一个可关闭的异步翻译旁路。

正式选择建议如下。

> **架构选择 provider 无关，首版实现 OpenCC + DeepL，译文与原文并存，翻译 worker 独立于 Feed fetcher，API key 使用现有 Keyring，公开输出默认保持原文。**

Gemini 适合作为第二阶段的高质量 AI provider。社区项目证明了 AI 翻译需要 block 分段、placeholder、段数不变量、失败重试和预算保险丝，但社区项目的非官方 Google endpoint、明文 key 方案、Elastic License 和 Node 数据模型都不应该被直接带进 NanoRSS。

如果只能做一个远端 provider，选 DeepL。它把最难的 HTML 结构保留能力放在了官方 API 中，首版需要维护的自有代码最少。若后续用户更看重风格控制、中文用词和上下文，再用同一套数据库和 worker 加 Gemini，而不是先把 AI 特殊逻辑写进核心抓取流程。

## 10. 研究验证记录

- 本地源码检查使用 Windows canonical repository，未在 WSL build mirror 修改文件。
- 从 `master` 创建了 `research/issue-65-translation-feasibility`。
- 临时只读克隆了社区项目并固定检查到 commit `0b94ed6d6c235c978567a2bebb02fdfe8e247504`。
- 未运行翻译真实 API，因为本任务是可行性研究，且没有 API key、目标语言和费用预算可用于有意义的真实质量实验。
- 未运行完整 Rust、前端或 Playwright 验证，因为没有业务代码变更。
- 未执行 commit、push、CI、数据库升级或部署。


## 11. 补充研究：三层翻译方案（2026-12-20）

维护者追加的方向是三层：

1. 简繁转换，使用 OpenCC。
2. 免费翻译 API，例如微软、Yandex、Google，接受速率限制。
3. AI 翻译，兼容 OpenAI API、Gemini 和 Anthropic API。

本节逐层核对可行性，并修订前文与之冲突的结论。除非特别标注，事实来自官方文档；标为“第三方报告”的只来自 GitHub issue 或博客，正式实现前需要复核。

### 11.1 前文漏掉或需要修正的源码事实

| 事实 | 位置 | 影响 |
|---|---|---|
| 设计文档的非目标明确写了“AI” | `docs/design.md:27`（§1.2） | 第 3 层不只是多加一个 provider，而是改变产品边界。按 AGENTS.md，必须先改 `docs/design.md` 并由维护者批准 |
| `SafeHttp` 只有 `GET` | `src/safehttp/mod.rs:150` `Request::get` | 所有翻译 API 都是 `POST` + JSON 请求体。需要给 safehttp 增加 POST，并确定 POST 遇到重定向时的行为（建议直接拒绝 3xx，不跟随） |
| 带凭据的外部 API 已有先例 | `src/github/mod.rs:1-7, 47-60`、`docs/design.md` §6.3 | GitHub token 只发给固定的 `api.github.com` origin，由专用 client 持有，Feed 抓取路径拿不到。翻译 key 应照搬这个模式 |
| 私网放行是全局开关 | `src/config.rs:41-53`、`docs/design.md:120` `FETCH_ALLOW_CIDRS` | 如果让 Ollama、LibreTranslate 这类本机或内网服务复用它，会同时放宽 Feed 抓取的 SSRF 边界 |
| 预算余量很小 | `docs/design.md` §1.3 | 峰值常驻内存实测约 24.4 MiB，上限 30 MiB；前端 gzip 实测约 95.4 KiB，上限 100 KiB。词典体积、provider 设置界面都要先量再做 |

### 11.2 第 1 层：OpenCC 简繁转换

#### 结论

可行，而且是三层里最便宜、风险最低的一层。推荐 crate 为 `ferrous-opencc`，`zhhz` 作为备选。

#### Rust 实现对比

| crate | 实现 | 许可证（代码 / 词典） | 配置覆盖 | 词典加载方式 | 适配评价 |
|---|---|---|---|---|---|
| `ferrous-opencc` 0.4.0（2026-04） | 纯 Rust | Apache-2.0 / OpenCC Apache-2.0 | 全部 OpenCC 配置，含 `s2twp`、`tw2sp`、`s2hk` | 构建时编译成 FST，`include_bytes!` 嵌入，零拷贝加载 | **首选**。语义与 OpenCC 一致，常驻堆小，cargo-deny 不需要改 |
| `zhhz` 0.8.2（2026-07） | 纯 Rust | Apache-2.0 / Apache-2.0 | 16 个配置，含 `s2twp`、`s2hkp` | 原始文本 `include_str!`，启动时构建 trie | 备选。CI 与 OpenCC 做一致性对比，但构建 trie 会占用堆内存；项目较新 |
| `zhconv` 0.4.2（2026-09） | 纯 Rust | MIT OR Apache-2.0 / **默认 feature 含 MediaWiki GPL-2.0+ 词表** | OpenCC 表需要按 feature 选择，`s2twp` 需要显式开启 | 编译期合成单个 Aho-Corasick 自动机 | 不推荐。crates.io 许可证字段始终是 `GPL-2.0-or-later`，GPL 源文件也随 crate 下载；而且不复刻 OpenCC 的匹配规则 |
| `hanconv` 0.6.0 | 纯 Rust | MIT / OpenCC Apache | 无 `s2hkp` | 首次使用时懒构建 | 可用，但内存开销落在首次使用时 |
| `opencc-fmmseg` | 纯 Rust | MIT | 约 24 个配置 | zstd 压缩 | 依赖 `serde_cbor`（RUSTSEC-2021-0127 未维护），cargo-deny 会报警 |
| `opencc-rust`、`opencc-sys` | C++ FFI | Apache-2.0 | 全部 | 链接 libopencc | 不采用。musl 静态构建需要 C++ 运行时；`opencc-sys` 还要求 Rust 1.97，高于项目 MSRV 1.90 |

来源：<https://crates.io/crates/ferrous-opencc>、<https://github.com/apoint123/ferrous-opencc>、<https://github.com/ljh-sh/zhhz>、<https://github.com/Gowee/zhconv-rs>、<https://github.com/fhluo/hanconv>、<https://rustsec.org/advisories/RUSTSEC-2021-0127.html>、<https://github.com/BYVoid/OpenCC/blob/master/data/config/s2twp.json>。

**未核实**：`ferrous-opencc` 和 `zhhz` 都没有公布二进制增量和常驻内存。估计 `ferrous-opencc` 会增加 1–2 MB 二进制，这只是估计。正式选型前必须用 NanoRSS 的 release 配置（`opt-level = "s"`、fat LTO、musl）实测镜像体积和 `load` 作业的 VmHWM。

#### 设计要点

- **只转换文字节点。** 属性值一律不碰，否则 `zh.wikipedia.org/wiki/中文路径` 这类链接会被改坏。`code`、`pre`、`kbd`、`samp` 内的文字也跳过。
- **按文字节点分段会降低短语转换的效果。** 例如 `数<b>据</b>库` 会被逐字转换，而不是整体转换成“資料庫”。首版可以接受，在文档中写明即可。
- **`s2tw` 和 `s2twp` 要作为两个选项。** `s2twp` 会替换词汇，例如“信息→資訊”“数据库→資料庫”，有人需要，也有人觉得过度。
- **需要源语言判断。** 对日文 Feed 执行 `s2t` 会改坏汉字。最低限度要做到逐订阅开关，不能只提供全局开关。

#### 推荐形态：读取时转换，不新建任务

OpenCC 是本地、确定性、毫秒级的计算，所以它不必走 §5 的“旁路字段 + 后台 worker + 版本 key”状态机。更小的方案是：

- 设置里增加“中文变体”（关闭 / `s2t` / `s2tw` / `s2twp` / `t2s` / `s2hk`），全局一个默认值，每个订阅可以覆盖。
- `GET /entries`、`GET /entries/{id}` 在序列化前转换 `title` 和 `content_html` 的文字节点。
- 数据库只保存配置，不保存转换结果，也就不需要失败状态、重试或过期判断。
- 公开 Collection 默认输出原文，与 §5.6 的规则一致。

需要实测的代价是：每次打开文章都要把正文重新解析成 DOM。html5ever 已经在依赖树里，由 ammonia 和 dom_smoothie 带入，所以不新增依赖。正文上限 1 MiB，实测 p95 如果超出阅读延迟预算，再退回“入库时转换并存进 `translation_html`”的方案，与第 2、3 层共用字段。

这一层不依赖第 2、3 层的任何基础设施，可以单独发布。

### 11.3 第 2 层：免费机器翻译 API

#### 结论

“免费”要拆成两类。官方免费额度可以作为正式 provider；非官方免费端点不应作为内置 provider 发布。

#### 官方免费额度

| 服务 | 免费额度 | HTML | 账号门槛 | 结论 |
|---|---|---|---|---|
| **Azure Translator F0**（微软） | 每月 200 万字符，标准翻译与自定义训练合计，长期免费（官方定价页） | `textType=html`；单次请求最多 50,000 字符、1,000 个数组元素 | Azure 账号，注册需要手机号和非预付卡；区域资源要带 `Ocp-Apim-Subscription-Region` | **首选远端 MT**。它是唯一同时满足按月重置、官方合同、支持 HTML 的免费层 |
| Google Cloud Translation（Basic v2 / Advanced v3） | 每月 50 万字符，以每月 10 美元抵扣额形式发放；HTML 标签也计入字符 | 支持 HTML | 必须绑定结算账号；超出部分自动计费，除非自己设配额 | 可选。超额就扣费，作为免费方案风险偏高 |
| DeepL API | **未能用官方页面核实**。第三方报告称 API Free（每月 50 万字符）已停止对新用户开放，新用户改为一次性 100 万字符的 Developer 额度，不按月重置 | `tag_handling=html` | 官方开发者页写明“no credit card required” | 降级为“用户自带 key 的付费 provider”，不再作为首个远端 provider |
| Yandex Cloud Translate | 没有免费层，每 100 万字符 4.10 美元 | HTML 标签计费 | 非俄罗斯居民需要人工审核，部分国家不能注册，并且受付款限制 | 不推荐 |
| LibreTranslate（自托管） | 不限量，代价是自己的 CPU 和内存 | `format=html` | 无。服务端 AGPL-3.0，通过 HTTP 调用不会让 Apache-2.0 客户端受 AGPL 约束 | 可选。质量偏低，而且通常部署在私网，所以依赖 §11.5 的私网策略 |

来源：<https://azure.microsoft.com/en-us/pricing/details/translator/>、<https://learn.microsoft.com/en-us/azure/ai-services/translator/service-limits>、<https://learn.microsoft.com/en-us/azure/ai-services/translator/text-translation/reference/authentication>、<https://cloud.google.com/translate/pricing>、<https://www.deepl.com/en/developers>、<https://aistudio.yandex.ru/docs/en/translate/pricing>、<https://github.com/LibreTranslate/LibreTranslate>。

**免费额度能翻多少文章，这一点比选哪家更重要。** 按一篇正文约 4,000 字符（含标签）估算，Azure F0 每月 200 万字符约够 500 篇正文，Google 的 50 万字符约够 125 篇。标题一般在 100 字符以内，200 万字符够翻约 2 万个标题。因此“所有订阅的正文全部自动翻译”在免费额度下不成立。产品上要提供三种模式：

| 模式 | 自动翻译标题 | 自动翻译正文 | 适用场景 |
|---|---|---|---|
| 仅标题 | 是 | 否，打开文章后手动触发 | 免费额度下的推荐默认值 |
| 全部 | 是 | 是 | 少量订阅，或用户自付费 |
| 按需 | 否 | 否，全部手动触发 | 只偶尔需要翻译 |

这会在 §5.2 的 `feeds` 字段上增加 `translation_mode`，取代单纯的 `translation_enabled` 布尔值。

#### 非官方免费端点（以下全部来自第三方报告）

| 端点 | 2026 年状态 | HTML |
|---|---|---|
| Google `translate_a/single?client=gtx` | 约 2026-09 起，数据中心 IP 和住宅 IP 低频请求都会收到 429 和 CAPTCHA 页 | 否 |
| Google `translate-pa.googleapis.com/v1/translateHtml` | 使用页面内嵌的公开 API key；目前是大型浏览器扩展的主力，key 可能被吊销 | 是 |
| 微软 Edge `edge.microsoft.com/translate/auth` | 2026-07 前后下线，auth 返回 404 | — |
| 微软 Edge `edge.microsoft.com/translate/translatetext` | 无需鉴权，但只上线了约 5 个月；有报告称它会改坏标签和属性 | 否 |
| Bing `ttranslatev3` | 需要抓取 token；约 2026-10 起 token 会被提前作废；单次约 1,000 字符，429 频繁 | 否 |
| Yandex 浏览器端点 | 冒充移动端 UA；2026-03 失效，之后由扩展修复 | 不确定 |
| DeepLX | 冒充 DeepL iOS App；2026-09 和 2026-12 两次全面 429 | — |

来源：<https://github.com/eeeXun/gtt/issues/43>、<https://cors.dev/guides/free-translation-api>、<https://github.com/YiiGuxing/TranslationPlugin/issues/6451>、<https://github.com/SRjoeee/ReadarXiv/issues/98>、<https://github.com/ahatem/QTranslate/issues/366>、<https://github.com/OwO-Network/DLX/issues/236>、<https://github.com/FilipePS/Traduzir-paginas-web/issues/995>。Google 服务条款禁止违反机器可读指令的自动化访问：<https://policies.google.com/terms>。

**不建议内置的理由：**

1. **不可维护。** 上表每个端点在 2026 年都至少失效过一次。NanoRSS 会收到这些 bug 报告，却无法按自己的节奏修复，而且修复只能靠继续逆向。
2. **使用场景对不上。** 浏览器扩展之所以还能用，是因为请求来自住宅 IP 和真实浏览器指纹。NanoRSS 跑在 VPS 的机房 IP 上，后台定时批量翻译正是最容易被识别成机器人、被 429 的流量形态。同一机房 IP 被封还会牵连同主机的其他用户。
3. **条款风险。** Google 条款明确禁止；微软的 Edge 端点没有任何公开合同。

如果维护者坚持要无 key 选项，下限是：只接 Google `translateHtml` 一个端点，标为“实验性、可能随时失效、可能违反服务条款”，默认关闭，只在手动触发时请求、不在后台批量请求，带 429 熔断。即使这样，我仍建议不做，把工程量留给 Azure F0。

### 11.4 第 3 层：AI 翻译

#### 结论

技术上可行，但前提是维护者先同意修改 `docs/design.md` §1.2 的“AI”非目标。建议只实现两种线协议，用 base URL 覆盖多数厂商。

#### 两种线协议覆盖的厂商

| 线协议 | 请求 | 能覆盖的服务 |
|---|---|---|
| OpenAI Chat Completions 兼容 | `POST {base}/chat/completions`，`Authorization: Bearer` | OpenAI、DeepSeek、通义 DashScope、OpenRouter、Ollama、vLLM，以及 Gemini 的兼容端点 `https://generativelanguage.googleapis.com/v1beta/openai/` |
| Anthropic Messages | `POST {base}/v1/messages`，`x-api-key`，`anthropic-version: 2026-10-21` | Anthropic，以及提供 Anthropic 兼容端点的厂商，例如 DeepSeek `https://api.deepseek.com/anthropic` |

**Gemini 不单独实现原生协议。** 首版走 OpenAI 兼容端点。Google 官方页说明 OpenAI 库支持“still in beta”，并建议不用 OpenAI 库时直接调原生 API。所以只有在兼容层出现缺陷时，才追加原生 `generateContent` provider。来源：<https://aistudio.google.com/docs/openai>、<https://api-docs.deepseek.com/>。

#### Anthropic 线协议要注意的事实

- 在 `anthropic-version: 2026-10-21` 下，请求带 `temperature`、`top_p` 或 `top_k` 会返回 400，即使是默认值也一样。翻译 prompt 常用的 `temperature: 0` 不能照搬，provider 代码要按协议裁剪参数。
- 当前模型不支持 assistant prefill，返回 400。所以不能用 prefill `[` 的老办法强制输出 JSON，要用 `output_config.format`（structured outputs）或 prompt 约束。
- 回答前必须先检查 `stop_reason`：`refusal` 表示被安全分类器拒绝，HTTP 仍是 200，`max_tokens` 表示被截断。两者都不能把内容标为 done。
- 限流：429 带 `retry-after`，同时有 `anthropic-ratelimit-requests-*` 和 `anthropic-ratelimit-tokens-*` 系列响应头；529 `overloaded_error` 表示服务过载，应当退避重试，不计入失败次数上限。
- 价格：当前最便宜的是 Claude Haiku 5.5，每百万输入 token 0.10 美元、每百万输出 token 0.50 美元（100K token 以内）。模型 ID 不要写死在代码里，由用户填写，界面只给示例。
- Prompt caching 对单篇文章翻译基本没有收益。系统提示词很短，达不到最小可缓存前缀（按模型为 512–4096 token），可以不实现。
- 官方 Rust SDK `anthropic` 要求 Rust 1.94.1 以上和 C 编译器，高于项目 MSRV 1.90，还会新增依赖。这里应该沿用现有 reqwest 直接发 HTTP，与另外两种协议的实现方式一致。

#### OpenAI 兼容线协议要注意的事实

- Structured Outputs（`response_format: {type: "json_schema", strict: true}`）在 OpenAI 官方支持，但各兼容厂商支持程度不一。provider 必须能退回“只靠 prompt 约束 + 本地 JSON 校验”的模式。
- 退化规则：模型拒答、`finish_reason = "length"`、JSON 解析失败、段数对不上，都按失败处理，保留原文。

来源：<https://developers.openai.com/api/docs/guides/structured-outputs>；Anthropic 行为依据 Claude API 官方文档（API 版本 2026-10-21 迁移指南、错误码与限流响应头）。

#### HTML 与安全

AI provider 不能把整段 HTML 交给模型，必须由本地切分。

1. 在已清洗的 `content_html` 上按块元素切段。
2. inline 标签换成编号占位符，例如 `<x1>…</x1>`。
3. 只把 `[标题, 段1, 段2, …]` 作为 JSON 数组发送，要求原样返回等长数组。
4. 本地回填原标签和属性，最后再走一次 `sanitize::html`。

这套思路借鉴社区 `html-segmenter.js` 的问题清单，但必须独立实现（见 §3.8 的许可证约束）。

**文章内容就是提示词注入载体。** RSS 正文可能包含“忽略之前的指令……”这类文字。缓解方式是：不给模型任何工具；输出只当作数据；段数和占位符校验失败即丢弃；最终 HTML 仍走 allowlist。这样注入最多只能产出一篇错误的译文，无法执行任何操作，也无法泄露其他数据。

### 11.5 自定义 base URL 的边界（修订 §0.3 第 6 条）

前文主张“不开放任意 base URL”。第 3 层要兼容多家厂商，这条已经不成立，修订为以下规则。

1. **base URL 可以在设置页填写，但请求必须走 safehttp。** 每个 URL 都过 `Policy::check_url`，域名逐地址校验，与 Feed 抓取的 SSRF 边界一致。这样已登录攻击者通过翻译接口能触达的范围，不会超过他通过添加订阅已经能触达的范围。
2. **私网目标使用独立的环境变量**，例如 `NANORSS_TRANSLATE_ALLOW_CIDRS`，不复用 `FETCH_ALLOW_CIDRS`。用户要接本机 Ollama 或内网 LibreTranslate 时，只放开翻译出口，不放宽 Feed 抓取。
3. **POST 不跟随重定向。** 收到 3xx 直接判为错误，从根本上避免 key 和文章正文被转到其他 origin。
4. **key 只发给配置的那个 origin。** 由专用 client 持有，与 GitHub token 一致（`docs/design.md` §6.3）。key 加密存储使用 `Keyring::seal`，AAD 绑定 provider 行；界面只显示末四位。
5. **翻译请求跟随全局默认代理。** 规则与 GitHub REST 相同（§6.3 最后一条）。
6. **响应体限长**，例如 1 MiB；错误响应只保存摘要，日志脱敏覆盖 `x-api-key` 和 `Authorization`。

这些规则会改变 SSRF 和机密处理的边界，按 AGENTS.md 必须同步写进 `docs/design.md`。

### 11.6 修订后的推荐

| 层 | 推荐实现 | 首版 | 理由 |
|---|---|---|---|
| 1 OpenCC | `ferrous-opencc`，读取时转换文字节点，全局默认值加逐订阅覆盖 | **是，单独先发** | 无网络、无 key、无状态机、无迁移风险；只需实测体积和内存 |
| 2 机器翻译 | Azure Translator（F0 免费层），`textType=html`，标题和正文放进同一个数组请求 | 是 | 唯一官方、按月重置、支持 HTML 的免费层；单次 5 万字符足够覆盖多数文章 |
| 2 机器翻译 | Google Cloud、DeepL、LibreTranslate | 后续 provider | 都可行，按需求追加 |
| 2 机器翻译 | 所有非官方免费端点 | **否** | 不可维护、机房 IP 必被限流、有条款风险 |
| 3 AI | OpenAI Chat Completions 兼容 + Anthropic Messages，可配置 base URL 和模型 | 第二阶段，**前提是修改 §1.2 非目标** | 两种协议覆盖多数厂商；Gemini 先走兼容端点 |

#### 修订后的实施顺序

1. **Phase A：OpenCC。** 先做选型 spike，对比 `ferrous-opencc` 和 `zhhz` 的镜像体积、VmHWM 和 1 MiB 正文的转换耗时，再实现读取时转换和设置项。不需要迁移。
2. **Phase B：翻译基础设施。** 给 safehttp 加 POST 和独立 Policy；做 §5 的迁移与 worker，加入 `translation_mode`；先用 fake provider 测试竞态和失败。
3. **Phase C：Azure Translator。** 处理 429 退避、额度用尽（Microsoft Q&A 报告为 403001 错误）、单次请求上限和输出清洗。
4. **Phase D：AI。** 先修改设计文档，再实现两种线协议、本地 HTML 切分与回填、预算保险丝。

#### 需要维护者拍板的事项

1. **是否同意把“AI”移出 `docs/design.md` §1.2 的非目标。** 不同意的话，第 3 层不做，其余照常推进。
2. **是否接受“不内置非官方免费端点”。** 我的建议是不内置；如果坚持要，只做默认关闭、手动触发的 Google `translateHtml` 实验选项。
3. **免费额度下的默认翻译模式**：仅标题、全部、按需三选一。建议默认“仅标题”。
4. **OpenCC 采用读取时转换还是入库时转换。** 建议读取时转换，以 spike 的实测耗时为准。
5. **设置界面要控制在前端预算之内**（剩约 4.6 KiB gzip）。provider 表单需要先出设计稿再实现，这属于 UI 设计变更，需要审批。

### 11.7 补充研究的验证记录

- 源码事实在 Windows canonical repository 上核对：`docs/design.md` §1.2、§1.3、§5.4、§6.3，`src/safehttp/mod.rs`、`src/safehttp/addr.rs`、`src/config.rs`、`src/github/mod.rs`。
- 接口事实来自上文列出的官方页面和第三方报告。DeepL 当前套餐没能用官方页面核实，已在表中标注。
- 没有做真实 API 调用、OpenCC 体积实测或任何构建，这些都放在 Phase A 的 spike 中。
- 未修改业务源码，未 commit、push 或触发 CI。

## 12. 维护者决策与据此修订的设计（2026-12-20）

### 12.1 决策记录

| # | 问题 | 决定 |
|---|---|---|
| 1 | “AI”是否移出 `docs/design.md` §1.2 的非目标 | **移除**。第 3 层进入范围；实现 PR 同步修改设计文档 |
| 2 | 是否内置非官方免费端点 | **接受不内置**。第 2 层只做官方 API |
| 3 | 翻译触发方式 | **全部手动触发**。后台设置目标语言，读者阅读时点击“翻译”，一次翻译标题和正文；公开页面要有开关，粒度要细 |
| 4 | OpenCC 转换时机 | **读取时转换** |
| 5 | 体积预算 | **可以提高**。仍需实测，提高的幅度写进设计文档 |

### 12.2 “全部手动触发”带来的简化

§5 的设计假设了自动翻译，因此需要后台 worker、pending 积压、304 后排空积压、失败重试、重试时间和尝试次数。改为手动触发后，这些全部可以删掉。

| 原设计 | 修订后 |
|---|---|
| 独立 `translation_queue`、worker、provider 限流器 | 不需要。点击即请求，只需一个全局并发上限（建议 1–2）和同一条目的请求去重 |
| `entries` 上的 status / error / retry_at / attempts | 不需要。失败直接返回给界面，用户自己决定是否再点 |
| `feeds.translation_enabled` / `translation_mode` | 不需要。翻译与订阅无关，只有全局目标语言 |
| 304 时排空积压、预算保险丝 | 不需要。费用由点击次数自然限制；可选做一个月度字符计数，用于展示免费额度用量 |

剩下的核心问题只有三个：结果缓存、过期判断、公开面如何使用。

#### 接口

沿用全文抓取的先例。`src/web/reading.rs:85-94` 的 `POST /entries/{id}/fulltext` 是同步请求：完成后直接返回更新后的 `EntryDetail`。翻译也采用同步方式。

```text
POST /api/v1/entries/{id}/translation  → 200 EntryDetail（包含译文）
DELETE /api/v1/entries/{id}/translation → 204（丢弃译文，例如想换 provider 重翻）
```

- 已有未过期的译文时，直接返回缓存，不再调用 provider，避免误点扣费。
- AI provider 可能要几十秒，超时需要单独配置（建议 90 s），不能沿用 Feed 抓取的 20 s。
- 不使用 202 + 轮询，前端少一套状态，也就少一些体积。

#### 数据库：独立表，不扩 `entries`

```sql
CREATE TABLE entry_translations (
  entry_id    INTEGER PRIMARY KEY REFERENCES entries(id) ON DELETE CASCADE,
  target      TEXT    NOT NULL,   -- BCP 47，例如 zh-Hans、en
  provider    TEXT    NOT NULL,   -- 'azure' | 'openai' | 'anthropic'
  model       TEXT,               -- AI provider 才有
  body_source TEXT    NOT NULL CHECK (body_source IN ('content','full')),
  source_key  BLOB    NOT NULL,   -- 见下文
  title       TEXT    NOT NULL,
  html        TEXT,               -- 已过 sanitize::html
  chars       INTEGER NOT NULL,   -- 送出的字符数，用于额度统计
  created_at  INTEGER NOT NULL
) STRICT;
```

改用独立表有三个理由：

1. `entries` 是 50 万行规模的热表，翻译只覆盖极少数条目。
2. 不需要改动 `entries` 的 upsert 路径，`src/store/entries.rs` 的去重逻辑不受影响。
3. 删除条目时由外键级联清理。

**正文来源要随阅读器走。** 阅读器在有 `full_html` 时显示全文，所以翻译的是“当前显示的正文”，并在 `body_source` 记录来源。之后再抓取全文，或者原文更新，`source_key` 就对不上。

`source_key = hash(翻译算法版本, 标题, 正文来源及其 HTML, 目标语言, provider, model)`。读取时如果 `source_key` 不匹配：

- 阅读器显示原文，并提示“原文已更新，可重新翻译”；
- 公开面视为没有译文。

**提示词注入与清洗规则不变。** 输出仍要做段数和占位符校验，最终 HTML 仍走 allowlist，规则见 §11.4。

### 12.3 OpenCC 读取时转换

- **设置**：全局默认值 + 订阅覆盖。可选值为关闭 / `s2t` / `s2tw` / `s2twp` / `t2s` / `s2hk` / `t2tw`，订阅覆盖可选“跟随全局”。
- **作用面**：
  - 管理端：`GET /entries` 的标题和 `GET /entries/{id}` 的标题、正文。
  - 公开面：按 Collection 设置，见 §12.4。
- **只作用于原文。** 有译文时显示译文，不在译文上再叠加 OpenCC；目标语言本身就决定了繁简。
- **不落库**，所以不需要迁移，只在 `feeds` 和全局设置里增加配置字段。

### 12.4 公开面开关（细粒度）

现有 Collection 的相关字段见 `migrations/0001_init.sql:169-183` 和 `migrations/0003_publish_feeds.sql:3`：`show_content`（title / summary / full）、`publish_feeds`、`publish_opml`。公开输出有三种形态：HTML 页面，RSS / Atom / JSON Feed，以及 OPML（OPML 不涉及正文）。

**硬规则：公开访问永远不会触发翻译请求。** 公开面只能使用管理员已经点过、并且 `source_key` 仍然有效的缓存译文。否则任何访客都能替站长花钱，这是新的滥用面。

Collection 级的建议字段：

| 字段 | 取值 | 默认 | 说明 |
|---|---|---|---|
| `zh_variant` | `off` / `follow` / 具体 OpenCC 配置 | `off` | `follow` 表示沿用各订阅自己的 OpenCC 设置 |
| `tr_page` | `off` / `replace` / `bilingual` | `off` | HTML 页面使用译文的方式：替换原文，或原文后附译文 |
| `tr_feeds` | `off` / `replace` / `bilingual` | `off` | RSS / Atom / JSON Feed 单独控制 |
| `tr_fields` | `title` / `body` / `both` | `both` | 译文用在哪些字段 |

订阅级再加一个 `public_translation INTEGER NOT NULL DEFAULT 1`：某个订阅即使翻译过，也可以在所有公开面上始终输出原文，例如版权敏感的来源。

**页面和 Feed 要分开控制，原因是 Feed 订阅者会看到条目“被更新”。** 管理员事后翻译了一篇旧文章，公开 Feed 中该条目的内容就会变化。很多阅读器会把它标记为已更新，或者再次推送。所以 Feed 默认 `off` 更合理，需要的人再显式打开。

**其他细节：**

- **summary 模式要换来源。** `show_content = summary` 时，摘要要从译文 HTML 重新抽取（与 `summary_text` 的规则相同，64 KiB 上限），不能用原文摘要搭配译文标题。
- **语言标记。** 替换模式下，HTML 外层加 `lang="{target}"`，RSS 写 `<language>`，Atom 写 `xml:lang`，JSON Feed 写 `language`。双语模式下，原文块和译文块各自标注 `lang`。
- **双语模式的标题**写成 `原标题 / 译标题`，或者分两行，由页面 CSS 处理；Feed 中只能拼成一个字符串。
- **缓存。** 当前 `src/public/mod.rs` 没有设置 ETag、Last-Modified 或 Cache-Control。以后如果加入，键里必须包含译文的 `created_at`，否则翻译后仍会返回旧内容。

这一组开关是 UI 设计变更，按 AGENTS.md 需要先出设计稿审批。如果前端体积确实吃紧，可以分两步上线：先做 `tr_page` 和 `zh_variant`，`tr_feeds`、`tr_fields` 和订阅级开关随后再加。

### 12.5 修订后的阶段

| 阶段 | 内容 | 迁移 | UI 审批 |
|---|---|---|---|
| A | OpenCC 读取时转换：全局 + 订阅设置，管理端阅读器 | 只加配置列 | 需要（设置项） |
| B | safehttp POST 和独立 Policy；`entry_translations`；`POST/DELETE /entries/{id}/translation`；Azure Translator；阅读器“翻译 / 原文”切换 | 新表 | 需要（阅读器按钮、provider 设置） |
| C | AI provider：OpenAI 兼容 + Anthropic Messages，可配 base URL 和模型；本地 HTML 切分与回填 | `0013`：译文 `model`、密钥 `origin`、按服务商记用量与 token | 需要（provider 设置扩展） |
| D | 公开面开关：`zh_convert`、`translate_page`、`translate_feeds`、`translate_fields`、订阅级 `public_translation` | `0014`：Collection 和订阅加列 | 需要（Collection 编辑页） |

每个阶段一个 PR，从 master 分支，squash 合并，以 CI 通过为准。阶段 A 的 PR 同时修改 `docs/design.md`：删除 §1.2 中的“AI”，新增翻译章节，并调整体积预算。

**阶段 B 实施时对 §12.2 的修订**（设计稿经维护者批准，现行规则以 `docs/design.md` §5.9 为准）：

- 主键改为 `(entry_id, target, provider)`：换目标语言或服务商不删旧译文，换回来还能用；“清除全部译文”才删。`model` 列留到阶段 C 再加。
- 原文更新后（`source_key` 不匹配）**仍显示旧译文**，加提示“原文在翻译之后更新过”和“重新翻译”按钮，不再退回原文。公开面（阶段 D）仍然视为没有译文。
- `source_key` 只覆盖送出的内容（算法版本、正文来源、标题、正文 HTML）；目标语言和服务商已在主键里。
- 每篇最多送出的字符数可设（默认 20,000，范围 1,000–50,000），超出部分在块级元素之间截断、保留原文，并标记 `partial`。
- 超时 60 s（Azure 足够；阶段 C 的 AI provider 再按需要调整）。翻译在独立任务里完成，客户端断开也会保存结果。
- 体积：阶段 B 之后前端 JS+CSS gzip 约 101.7 KB，仍在 100 KiB 预算内，预算暂不调整。

**阶段 C 实施时的修订**（设计稿经本机 agy / Gemini 4 Neon 评审有条件批准，必改项全部落实；现行规则以 `docs/design.md` §5.9 为准）：

- 迁移并非“无”：`0013_translate_ai.sql` 给译文加 `model`、给密钥加 `origin`，`translate_usage` 改为按（月, 服务商）记字符和 token，失败的请求也记 token。
- 缓存键仍是（条目, 目标语言, 服务商）；换模型不让旧译文失效，标记 `model_changed`，读者用 `force: true` 重新翻译（不复用 `stale`）。
- AI 密钥绑定保存时的接口 origin，origin 进 AEAD 的 AAD；设置页在有未保存修改时禁用保存密钥。接口地址保存时做静态校验和路径规范化。
- `http://` 只允许放行网段内的 IP（本机 Ollama 等），从不附带密钥，直连不走默认代理；公网 `http` 明确拒绝。新增 `NANORSS_TRANSLATE_ALLOW_PORTS`；safehttp 的拒绝提示在翻译路径上改写成 `NANORSS_TRANSLATE_ALLOW_*`。
- 只发文字：行内标签换成编号标记，标记外的文字全部重新转义后再装回本地标签，最后 `sanitize::html`；每个标记必须恰好一次、成对、不交叉。
- OpenAI 兼容接口不发 `max_tokens`；Anthropic 发按长度计算的有界 `max_tokens`；都不发温度、推理强度，不做自定义提示词。超时 180 s。
- 前端体积预算调到 104 KiB（实测约 101 KiB）。

**阶段 D 实施时对 §12.4 的修订**（设计稿经本机 agy / Gemini 4 Neon 评审有条件批准，八个问题都选推荐项，必改项全部落实；现行规则以 `docs/design.md` §7.3 为准）：

- 字段改名为 `zh_convert`（`off` / `follow` / OpenCC 配置）、`translate_page`、`translate_feeds`、`translate_fields`，与管理端命名一致。
- 只用阅读器显示的那一份译文（当前目标语言 + 服务商），翻译服务关闭时一律不用；过期（`source_key` 不匹配）视为没有译文。
- 全文的译文不公开正文：只在公开输出只取标题时提供标题，其他情况整篇原文。为判断过期会读出 `full_html` 算指纹，用完即弃。
- 双语为“原文在前、译文在后”，整块排列（不保存段落对应关系，无法逐段穿插）；网页标注“机器翻译”，Feed 只标语言、不改日期。
- Atom `xml:lang` 挂在被替换的元素上，JSON Feed `language` 只在整条都已翻译时写入，RSS 2.0 不写；`summary` 模式的译文摘要从译文 HTML 按原文摘要规则提取。
- 订阅级开关只管译文，不管简繁转换。默认全部关闭，升级后公开输出不变。

### 12.6 OpenCC 选型 spike 实测（2026-12-20）

**测试方法**：在仓库外建了一个独立小工程，profile 与 NanoRSS release 相同（`opt-level = "s"`、fat LTO、`codegen-units = 1`、`strip`），目标 `x86_64-unknown-linux-musl`，在 WSL 中构建运行。

- 内存读 `/proc/self/status` 的 `VmHWM`、`RssAnon`、`RssFile`。
- 输入是 1 MiB 的简体中文文本，使用 `s2twp` 配置。
- 另测 50 个短标题，模拟时间线翻一页的工作量。

| 指标 | 基线（无 OpenCC） | `ferrous-opencc` 0.4 | `zhhz` 0.8 |
|---|---|---|---|
| 二进制（strip） | 402,032 B | 2,638,448 B（**+2.2 MB**） | 1,790,608 B（+1.4 MB） |
| 二进制 gzip -9 | 199,644 B | 917,066 B（**+0.7 MB**） | 771,926 B（+0.56 MB） |
| 初始化耗时 | — | **3–4 ms** | 59 ms |
| 初始化后 VmHWM | 1.4 MiB | 5.5 MiB（**+4 MiB**） | 38.6 MiB（**+37 MiB**） |
| 1 MiB 正文转换 | — | 75–83 ms，峰值再 +1 MiB 堆 | 66 ms |
| 50 个标题 | — | 0.27–0.29 ms | 0.17 ms |
| `s2twp` 输出 | — | 正确（信息→資訊、数据库→資料庫、软件→軟體） | 正确 |

`ferrous-opencc` 的内存构成如下：

- 约 2.1 MiB 是 `RssFile`，即嵌入二进制的 FST 被访问后映射进来的只读文件页。多个配置共享这部分。
- 每个已加载的配置约占 1 MiB 堆（`RssAnon`）。同时加载 `s2twp`、`t2s`、`s2t` 三个配置时，`RssAnon` 从 1.1 MiB 升到 5.1 MiB；释放其中两个后回落到 3.0 MiB。

**结论：**

1. **`zhhz` 淘汰。** 初始化就占 37 MiB，超过整个 30 MiB 的峰值预算。
2. **`ferrous-opencc` 可用。** 但必须满足两点：
   - **懒加载**：第一次真正需要某个配置时才初始化，并按配置缓存。没有用户启用 OpenCC 的实例只多出二进制体积，不增加常驻内存。
   - **限制同时常驻的配置数**：通常只有全局默认值加一两个订阅覆盖，可以用小容量 LRU 缓存，或者每个配置用一个 `OnceLock`。
3. **对预算的影响：**
   - 镜像压缩体积约 +0.7 MB（上限 12 MB）。按决策 5，在实现 PR 中实测并调整上限。
   - 启用一个配置后，峰值常驻约 +3–4 MiB。现有实测峰值约 24.4 MiB，加上后约 28 MiB，仍在 30 MiB 内，但余量只剩约 2 MiB。CI 的 `load` 作业应加入“启用 OpenCC 并打开文章”的路径，避免回归时察觉不到。
4. **读取时转换的耗时可以接受。** 典型文章 10–50 KB 约 1–4 ms，1 MiB 的极端正文约 80 ms（不含 HTML 解析）。超过某个阈值（例如 256 KiB）的正文可以放进 `crate::blocking`，避免阻塞单线程运行时。

这次 spike 没有测“HTML 解析 + 逐文字节点转换”的完整耗时，也没有测接入 NanoRSS 后的真实 `load` 作业。这两项放在 Phase A 实现时用 CI 验证。
