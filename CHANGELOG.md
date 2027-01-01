# Changelog / 更新日志

All notable changes are recorded here, in English and Chinese. Versions follow [Semantic Versioning](https://semver.org/); release tags are `vX.Y.Z`.

所有重要变更都记录在这里，中英文对照。版本号遵循[语义化版本](https://semver.org/lang/zh-CN/)，发布 tag 为 `vX.Y.Z`。

## [Unreleased]

## [0.2.12] - 2027-01-01

### English

**Fixed**
- Atom feeds with an empty `<content src="..." type="image"/>` thumbnail can be added and refreshed again. NanoRSS skips that malformed thumbnail and keeps the article body, summary and inline images. Thanks to [@xm-18y](https://github.com/xm-18y) for the report and sample feed (#122) and [@DBrotkatze](https://github.com/DBrotkatze) for the fix and regression tests (#123).

**Changed**
- Update ammonia to 4.2.7, Tokio to 1.55 and quick-xml to 0.43 for OPML and public feeds. Refresh tracing, httpdate, Playwright, the mise build image and CI actions (#124). No database migration is needed.

### 中文

**修复**
- 部分 Atom 源用空的 `<content src="..." type="image"/>` 标记外链缩略图，导致整个订阅添加或刷新失败。现在会跳过这种格式有误的缩略图，保留文章正文、摘要和正文里的图片。感谢 [@xm-18y](https://github.com/xm-18y) 报告问题并提供示例订阅（#122），感谢 [@DBrotkatze](https://github.com/DBrotkatze) 提交修复和回归测试（#123）。

**变更**
- 更新 ammonia 至 4.2.7、Tokio 至 1.55，OPML 和公开订阅输出使用的 quick-xml 升至 0.43。同时更新 tracing、httpdate、Playwright、mise 构建镜像和 CI 所用的 Actions（#124）。无需数据库迁移。

## [0.2.11] - 2026-12-22

### English

**Changed**
- Update dependencies: SQLite 3.55.0 (`rusqlite` 0.44), `rustls` 0.23.49, `tokio` 1.54.2 and Svelte 5.61. "Mark all read" now marks entries one by one in the same transaction, because the new SQLite would otherwise hold a copy of every changed page in memory. Nothing changes in how the app is used, and there is no new migration.

**Development**
- Update Playwright to 1.66, Vite to 8.4.3, the mise build image and the CI actions.

### 中文

**变更**
- 更新依赖：SQLite 3.55.0（`rusqlite` 0.44）、`rustls` 0.23.49、`tokio` 1.54.2、Svelte 5.61。「全部标为已读」改为在同一事务里逐条标记，否则新版 SQLite 会把改动的每一页都在内存里留一份副本。使用方式不变，也没有新的数据库迁移。

**开发**
- 更新 Playwright 1.66、Vite 8.4.3、mise 构建镜像和 CI 所用的 Actions。

## [0.2.10] - 2026-12-22

### English

**Added**
- Simplified/Traditional Chinese conversion as you read (first step of #65). Settings › General › Reading has a "Chinese conversion" choice (Simplified → Traditional, Taiwan or Hong Kong variants, Taiwanese phrasing, or Traditional → Simplified), and each subscription can follow it, choose its own, or turn it off. Titles, summaries and article text are converted when the reader shows them; what is stored never changes, so switching it back is instant and nothing is fetched again. In articles only text is converted: links, image addresses and code stay as they are. It uses OpenCC's tables (`ferrous-opencc`, pure Rust); a table is built the first time a setting uses it. Public pages keep showing the original text. Migration `0011_zh_convert.sql` adds `feeds.zh_convert`.
- Translation on request (second step of #65). With a service set up in the new Settings › Translation section, the reader gets a Translate button (key `t`) next to Full text: it sends the title and the text you are reading to Azure Translator and shows the translation in place; pressing it again shows the original without another request. An article you did not ask for is never translated, and public pages keep showing the original. Translations are kept per article, target language and service; when the original changes afterwards, the old translation stays with a notice and a Translate again button. Code blocks are left untranslated, and the list can show translated titles. Answers are sanitised like feed content. The key is stored encrypted, shown only by its last four characters, and sent only to the service; the section also tests the connection, shows the characters sent this month and clears kept translations. Requests use their own private-network allowlist (`NANORSS_TRANSLATE_ALLOW_CIDRS`) and the default network, as POSTs that follow no redirect. Migration `0012_translations.sql` adds `entry_translations`, `translate_keys` and `translate_usage`.
- AI translation (third step of #65). Settings › Translation can also use an OpenAI-compatible API (OpenAI, DeepSeek, OpenRouter, a local Ollama or vLLM…) or the Anthropic API, each with its own endpoint, model and key. Only the text is sent: formatting and links become numbered marks, code blocks stay on the server, and the answer is checked mark by mark before the original tags are put back and the result is sanitised, so a model cannot add markup or links. The article names the model ("Translated into English by … · AI"); after the model is changed, a kept translation offers Translate again. An AI key is bound to the endpoint it was saved for and sent only over https; a plain-http endpoint is allowed only for an opened private address, is reached directly, and never gets a key. New refusal, truncation and mismatch errors say what went wrong, and Settings shows the tokens each service reported this month, failed requests included. `NANORSS_TRANSLATE_ALLOW_PORTS` opens ports beyond 80/443 (such as 11434). Translation requests may now take up to 180 s. Migration `0013_translate_ai.sql` adds the model and the key's endpoint, and counts usage per service.
- Long articles are translated in parts, ahead of your reading, with no length limit. Translate waits only for the title and the part on screen; each further part is requested before you reach it, judged by how fast you scroll and how long the service takes, and never more than two parts ahead. Until then the original is shown below a quiet line that says so, where you can also translate all the rest or pause it. Text you are reading does not move when a part comes in. A part the service cannot translate can be tried again on its own; a rate limit is counted down and retried; a service failure stops further requests until you retry. What is translated is kept, so an article continues where it stopped. AI services get the title and its translation with every later part, for consistent wording. Public pages use only finished translations (an unfinished one lends its title where only titles are used). Migration `0015_translation_parts.sql` adds `translation_parts`.
- Languages on public pages (fourth step of #65). Settings › Public page has a new Language group: Chinese conversion of the original text (off, as the reader converts, or one conversion for every feed), and whether the page and the RSS output use kept translations, each off, replacing the original, or bilingual (the original, then the translation), for titles, text or both. Only the translation the reader shows is used, and only while it still matches the original; a translation of fetched full text lends its title alone, since public pages never show full text. Translated parts carry their language (`lang`, Atom `xml:lang` on the very elements, JSON Feed `language` when the whole item is translated) and are marked as machine translated on the page; feed dates do not change. A subscription can keep its articles original on public pages ("Use translations on public pages" in its editor). Visitors never cause a translation request, and everything is off by default, so public output does not change on upgrade. Migration `0014_public_translation.sql` adds the collection settings and `feeds.public_translation`.

**Development**
- Raise the CI frontend JS+CSS gzip budget from 100 KiB to 106 KiB (`docs/design.md` §1.3).

### 中文

**新增**
- 阅读时简繁转换（#65 的第一步）。设置 › 通用 › 阅读里新增「简繁转换」（简体 → 繁体，可选台湾、香港用字或台湾惯用词；也可繁体 → 简体），每个订阅可以跟随它、单独选择或关闭。标题、摘要和正文在阅读器显示时转换，保存的原文永不改变，所以改回去立即生效，也不会重新抓取。正文只转换文字，链接、图片地址和代码保持原样。使用 OpenCC 词典（`ferrous-opencc`，纯 Rust），每种转换在第一次被设置用到时才加载。公开页面仍显示原文。迁移 `0011_zh_convert.sql` 新增 `feeds.zh_convert`。
- 手动触发的翻译（#65 的第二步）。在新的「设置 › 翻译」里配好服务后，阅读器「全文」旁多一个「翻译」按钮（快捷键 `t`）：把标题和正在阅读的正文发给 Azure Translator，在原处显示译文；再点一下切回原文，不再发请求。没点过翻译的文章不会被翻译，公开页面仍显示原文。译文按文章、目标语言和服务分别保存；之后原文有更新时，保留旧译文并提示，可以「重新翻译」。代码块不翻译；列表可以显示译文标题。返回的译文像 Feed 内容一样清洗。密钥加密存储，只显示末四位，只发送给翻译服务；设置页还可以测试连接、查看本月已送出的字符数、清除已保存的译文。请求有自己的私网放行列表（`NANORSS_TRANSLATE_ALLOW_CIDRS`），走默认网络，以不跟随重定向的 POST 发出。迁移 `0012_translations.sql` 新增 `entry_translations`、`translate_keys`、`translate_usage`。
- AI 翻译（#65 的第三步）。「设置 › 翻译」还可以选 OpenAI 兼容接口（OpenAI、DeepSeek、OpenRouter、本机 Ollama 或 vLLM 等）或 Anthropic 接口，各自有接口地址、模型和密钥。只发送文字：格式和链接换成编号标记，代码块留在服务器上；回答逐个核对标记后才装回原来的标签并清洗，模型加不进任何标签或链接。文章注明所用模型（「由 … 译为简体中文 · AI」）；换模型后，已保存的译文会提示「重新翻译」。AI 密钥绑定保存时的接口地址，只经 https 发送；http 地址只允许已放行的内网地址，直连且从不附带密钥。新增模型拒绝、回答截断、结构不符等错误提示；设置页显示各服务商本月报告的 token 数（含失败的请求）。新增 `NANORSS_TRANSLATE_ALLOW_PORTS`，放行 80/443 以外的端口（如 11434）。翻译请求超时放宽到 180 秒。迁移 `0013_translate_ai.sql` 记录译文模型和密钥所属地址，并按服务商统计用量。
- 长文分段翻译，赶在你读到之前译好，不再有篇幅上限。点「翻译」只等标题和眼前这一部分；后面的部分按滚动速度和服务耗时预测，提前请求，最多领先两个部分。还没译到的地方先显示原文，上方有一行小字说明，也可以在那里「翻译剩余部分」或暂停。新的部分译好时，正在读的文字不会移动。某一部分译不了可以单独重试；遇到限流会倒计时后重试；服务出错则停止请求，等你重试。已译的部分会保存，下次接着译。AI 服务翻译后续部分时会附上标题及其译文，保持用词一致。公开页面只使用译完的译文（只取标题的地方可以用未译完译文的标题）。迁移 `0015_translation_parts.sql` 新增 `translation_parts`。
- 公开页面的语言（#65 的第四步）。「设置 › 公开页面」新增「语言」一组：原文的简繁转换（不转换、跟随阅读器设置，或对所有订阅用同一种转换）；网页和 RSS 输出分别选择是否使用已保存的译文：关闭、替换原文或双语对照（原文在前、译文在后），作用于标题、正文或两者。只使用阅读器显示的那份译文，且原文之后没有更新；正文来自全文的译文只提供标题，因为公开页面从不输出全文。译文部分标注语言（`lang`；Atom 的 `xml:lang` 只挂在对应元素上；JSON Feed 只在整条都已翻译时写 `language`），网页上注明「机器翻译」；Feed 的日期不变。订阅可以在编辑里关闭「公开页面使用译文」，始终输出原文。访问公开页面不会发起翻译请求；默认全部关闭，升级后公开输出不变。迁移 `0014_public_translation.sql` 新增集合的语言设置和 `feeds.public_translation`。

**开发**
- 按 `docs/design.md` §1.3 将 CI 前端 JS+CSS gzip 预算由 100 KiB 调整为 106 KiB。

## [0.2.9] - 2026-12-19

### English

**Fixed**
- Logs: the server no longer floods its log with `WARN html5ever::tree_builder: foster parenting not implemented`, one line for every misplaced table cell in a feed body or fulltext page. The HTML parser's warnings are stale (it does the foster parenting right after saying it cannot), so `html5ever` is now held to errors unless `NANORSS_LOG` names it.
- Backend lifecycle & state integrity (migration `0010_lifecycle.sql`): preserve RSS `<ttl>` separately from HTTP cache floors on unchanged `200 OK` responses; guard mark-all-read watermarks, first-fetch/GitHub rollbacks, in-flight fulltext writes, and site-icon caching against SQLite rowid reuse and stale URLs; report resumed never-succeeded feeds as `pending` rather than `ok`; reset `error_count` on feed URL changes and GitHub moves; schedule next fetches from response completion time; separate `password_version` from transparent Argon2id rehashes so concurrent logins or password changes never fail spuriously; and reconcile GitHub repo renames and default-branch collisions declaratively without resetting untouched sources.
- HTTP, public pages & parsing: clamp `rfc822` dates to avoid panics on extreme timestamps, keep pre-1970 public dates consistent, enforce `max_items` across tie groups and entry `Next` links while preserving permalinks, escape `NANORSS_BASE_URL` in public XML/HTML, validate and canonicalize proxy hosts strictly, stop right-to-left `X-Forwarded-For` parsing on unparseable hops and normalize IPv4-mapped CIDRs, strip XML 1.0 illegal control characters in OPML export, tighten raw-text end-tag boundaries in HTML stripping and discovery, accept bare `host:port/path` URLs, validate non-empty `before` cursors, preserve JSON `ApiError` responses and `413`/`415` statuses on `/api/v1`, accept case-insensitive `Accept` and spaced `q = 0`, verify sanitized fulltext has visible text, and clean up failed backups inside the writer transaction.
- Frontend UX & state machines: allow retrying failed offline language switches with a controlled `Dropdown`; disarm and block invisible `Mark all read` confirmations in Focus Mode and phone article view; unify `n`/`p` keyboard highlight and `m`/`s`/`v` targeting cleanly; reconcile concurrent `entries` pagination, `open`/`load`, and `markAllRead` with in-flight optimistic mutations; surface partial boot failures when navigating from Settings to Reader; model `FeedEditor` intervals explicitly (`auto` vs `fixed`) and clear stale errors on disabled controls; drop clean drafts automatically after pruning deleted references; include `proxies` and `settings` in Feeds dependencies; lock `AddDialog` during `subscribing`; serialize `Public` save/rotate and preserve concurrent edits; isolate in-flight actions in `Folders`, `Proxies`, `Github`, `Account`, `Opml`, and `Feeds`; fix `watch` deadline extension, dynamic `aria-describedby` preservation, `Modal` native close cleanup, and strict `/settings/:slug` routing.

**Development**
- Remove proven legacy/dead code (`FeedHealth`, unreachable `is_generated()`, public `strip_inert` re-export, write-only `set_backfilled`, duplicate proxy password length check, unused TS exports, stale doc references, and zero-`.await` `#[tokio::test]` markers), and add Rust, frontend unit, and 11 Playwright E2E regression tests across Chromium, Firefox, and WebKit.

### 中文

**修复**
- 日志：不再被 `WARN html5ever::tree_builder: foster parenting not implemented` 刷屏（订阅正文或全文页面里每有一处错位的表格内容就打一条）。HTML 解析器的这类警告是过时的提示（打完日志后它照样完成了 foster parenting），现在 `html5ever` 默认只输出错误级别，除非 `NANORSS_LOG` 里显式写到它。
- 后端生命周期与状态一致性（迁移 `0010_lifecycle.sql`）：在内容未变的 `200 OK` 响应中将 RSS `<ttl>` 与 HTTP 缓存下限分开保存；为“全部标为已读”水位、首抓/GitHub 回滚、在途全文写入和站点图标缓存补齐身份与单调序号校验，防止 SQLite rowid 复用和过期 URL 覆盖；恢复从未成功过的订阅时状态正确显示为 `pending` 而非 `ok`；修改订阅地址与 GitHub 迁址时重置 `error_count`；按响应完成时刻计算下次抓取时间；将 `password_version` 与透明 Argon2id 重哈希解耦，消除并发登录/改密的误报 `401`/`403`；对 GitHub 仓库改名和默认分支冲突改为声明式对账，不再误重置未改动源。
- HTTP、公开页与解析：为 `rfc822` 日期加上界钳制避免极端时间戳触发 panic，统一 1970 年前公开页日期显示，在同时间戳并列分页和文章页「下一篇」导航中严格遵守 `max_items`（保留直链可读），对公开页 XML/HTML 中的 `NANORSS_BASE_URL` 进行转义；严格校验并规范化代理主机地址；`X-Forwarded-For` 自右向左遇到无法解析的条目即停止并统一 IPv4 映射 CIDR；OPML 导出剥离 XML 1.0 非法控制字符；收紧 HTML 原始文本闭标签边界；支持无协议头的 `host:port/path` 订阅地址；拒绝空串 `before` 游标并在 `/api/v1` 提取器报错时保留 JSON `ApiError` 与 `413`/`415` 状态码；支持不区分大小写的 `Accept` 和带空格的 `q = 0`；全文抽取改为校验清洗后的可见文本；在写入线程内清理失败的备份文件。
- 前端体验与状态机：受控 `Dropdown` 支持离线切换英文失败后重试；专注模式和手机文章视图下自动解除并禁止隐藏的「全部标为已读」确认；统一 `n`/`p` 键盘高亮与 `m`/`s`/`v` 目标；协调 `entries` 分页、加载/打开与全部已读同在途乐观修改之间的竞态；从设置切回阅读器时正确提示启动期部分加载失败；将 `FeedEditor` 抓取间隔显式建模为自动/固定并清理禁用控件残留错误；清理关联引用后若草稿回到基线自动移除「未保存」标记；补全订阅设置页 `proxies`/`settings` 依赖；锁定 `AddDialog` 订阅中状态；串行化公开页保存/换址并保留并发编辑；隔离 `Folders`/`Proxies`/`Github`/`Account`/`Opml`/`Feeds` 的并发任务状态；修复 `watch` 续期、动态 `aria-describedby`、`Modal` 原生关闭清理及 `/settings/:slug` 严格路由。

**开发**
- 清理已取证的遗留/死代码（掩盖缺陷的测试专用 `FeedHealth`、不可达的 `is_generated()`、冗余 `pub use strip_inert`、只写不读的 `set_backfilled`、重复代理密码长度检查、多余 TS 导出、过时文档引用及无 `.await` 的 `#[tokio::test]`），并新增覆盖全部修复的 Rust、前端单元及 11 个跨 Chromium/Firefox/WebKit 的 Playwright E2E 回归测试。

## [0.2.8] - 2026-12-17

### English

**Fixed**
- Subscriptions: Unsubscribe did nothing, from a subscription's editor and from the bulk toolbar alike. The settings page undid every in-place confirmation as soon as it was armed, so Confirm never appeared and no request was sent (#93).
- Results said in place (the bulk toolbar, a subscription after it was saved or refreshed, Refresh all) came out as 「Operation failed: Illegal invocation」 in browsers, although the change had been made: pausing several subscriptions paused them and then reported a failure (#94).

**Performance**
- SQLite now allocates through mimalloc like the rest of the server. On musl's own allocator its page-sized blocks fragmented the heap and kept two or three MiB of freed memory resident after a refresh of every feed; peak memory under the CI load drops from about 30 MiB to about 24 MiB, and memory after the load settles drops by about 6 MiB.

**Development**
- The memory load gate is judged on the median of five runs instead of three.

### 中文

**修复**
- 订阅：无论在单个订阅的编辑器里还是在批量操作栏里，点「退订」都没有反应。设置页会在原位确认刚出现时立即把它撤销，因此「确认退订」从未出现，也不会发出请求（#93）。
- 在原位显示的操作结果（批量操作栏、保存或刷新单个订阅后、全部刷新）在浏览器里会显示成「操作失败：Illegal invocation」，而操作其实已经成功：例如批量停用抓取后订阅已停用，操作栏却提示失败（#94）。

**性能**
- SQLite 改为与服务其余部分一样经 mimalloc 分配内存。此前它用 musl 自带的分配器，约一页大小的块把堆打碎，全部订阅更新一轮后有两三 MiB 已释放的内存一直常驻；CI 负载下的峰值内存由约 30 MiB 降到约 24 MiB，负载结束后的常驻内存降约 6 MiB。

**开发**
- 内存负载门槛改为按五次运行的中位数判定（原为三次）。

## [0.2.7] - 2026-12-15

### English

**Fixed**
- Public page: the 「Subscribe」 label in front of the feed formats now sits on the links' baseline (its feed icon had supplied the label's baseline and lifted it about 3px), and on an article's own page a long collection name in the back link ends in an ellipsis instead of pushing the page past the screen.
- Settings on touch screens: a number's unit (articles, minutes, days) sits on the number's baseline instead of 1–2px above it, and the `/p/` prefix of the public address grows with its 16px slug.

### 中文

**修复**
- 公开页面：格式链接前的「订阅」标签与 RSS / Atom 等链接回到同一基线（此前由订阅图标的底边充当标签基线，使其上浮约 3px）；文章页返回链接中过长的合集名改为省略号截断，不再把页面撑出屏幕。
- 触屏设置页：数字输入框内的单位（篇、分钟、天）与数字对齐到同一基线，不再高出 1–2px；公开地址的 `/p/` 前缀随 16px 的 slug 一起放大。

## [0.2.6] - 2026-12-14

### English

**Performance**
- Borrow UTF-8 full-text pages zero-copy, cap `strip_inert` upfront buffer capacity, free raw/stripped buffers before Readability parses, and share the global fetch concurrency semaphore during background auto-fulltext to keep peak RSS comfortably under 30 MiB.

**Fixed**
- Protect concurrent feed edits, icons, and public permalinks with `config_rev` and `public_salt` (migration `0009_state_and_identity.sql`), clear `body_hash` on `confirm_unchanged` mismatch, exclude in-flight feeds from `feeds::due` to prevent head-of-line starvation, hold newly created subscriptions during first fetch, and separate bounded icon/full-text queues.
- Decouple mark-all-read watermarks from `sort_at` (keeping newly arrived back-dated entries unread and fixing `order=asc`), require strict fields on `Scope` and auth bodies, roll back `PATCH /collections/{id}` on `409 slug_taken`, enforce `MAX_CREDENTIAL` on `PATCH /proxies/{id}`, allow full settings on `POST /feeds` (fixing resubscription for custom-UA/paused feeds), and fix `test_proxy` non-2xx errors, same-second backups, and static-file method/root/ETag handling.
- Fix OPML `xmlUrl` 300-character truncation and preserve `user_title` via `nanorss:userTitle`; strip XML 1.0 illegal control characters in public RSS/Atom/OPML; make `strip_inert` and `discover::tags` quote- and raw-text-aware; preserve `Accept` and strip `#fragment` across redirects; enforce `Plan::floor` under negative jitter; fix `Store::read` connection-pool bounds and `BEGIN DEFERRED` snapshot isolation; and fix GitHub `update_repo` conflict handling, token CAS, and `commit_entry` dates.
- Fix SPA bugs and elevate remaining implicit state machines (`arm`, `watch`, `keys`, `route`, `lang`, `dates`, `fields`): sign out on `401` from `/auth/password`, key `FeedIcon` errors by `(id, icon)`, show deep-linked/loading/failed articles on phones, serialize optimistic read/star toggles, fix `Dropdown` `tick()` and `Tab` on bulk menus, prevent duplicate-key crashes in `Article`/`Opml`, make `i18n` catalog reactive, and send raw OPML bytes.

**Security**
- Update `serde_json` from `1.0.154` to `1.0.157` (`RUSTSEC-2026-0650`).

**Development**
- Remove proven dead/legacy code and assets (unused `#i-read`/`#i-link` SVG symbols, retired `en.json` key, `--fs-2xl`, `FolderBody.position`, unused `skip_hours`/`skip_days` scheduling reads, obsolete E2E Brotli fixtures, and `scale_tests.rs` dead flag); rewrite bug-hiding tests and add `i18n.test.ts`, sprite/public-palette parity checks, HTTP proxy/redirect/auth coverage, and 150+ regression tests.
- Raise the CI frontend JS+CSS gzip budget from 92 KiB to 100 KiB (`docs/design.md` §1.3).

### 中文

**性能**
- 全文抽取改为 UTF-8 零拷贝借用、限制 `strip_inert` 预分配容量、在 Readability 解析前释放原始与剥离后缓冲区，并让后台自动全文共享全局抓取并发许可，使负载峰值内存稳定保持在 30 MiB 预算以下。

**修复**
- 新增 `config_rev` 与 `public_salt`（迁移 `0009_state_and_identity.sql`）防止在途抓取/图标覆盖并发编辑并保持改址/重定向/仓库改名后的公开链接与 RSS guid 稳定；`confirm_unchanged` 失配时正确清空 `body_hash`；`feeds::due` 排除在途订阅消除慢主机队头阻塞；新建订阅首抓期间短时防调度抢占；拆分有界去重的图标与全文后台队列。
- 将“全部标为已读”水位与 `sort_at` 解耦（晚到早日期条目保持未读并修复 `order=asc`）；`Scope` 与认证请求体启用严格字段校验；修复 `PATCH /collections/{id}` 返回 `409 slug_taken` 时的半提交与 `PATCH /proxies/{id}` 绕过密码长度限制；`POST /feeds` 支持完整参数以修复自定义 UA / 已暂停源的重新订阅；修复代理测试非 2xx 空错误、同秒备份竞态及静态文件 `405`/根路径/`ETag`。
- 修复 OPML 导入将 `xmlUrl` 静默截断在 300 字符的问题，并通过 `nanorss:userTitle` 在导出导入往返中保留自定义标题；公开 RSS/Atom/OPML 剥离 XML 1.0 非法控制字符；`strip_inert` 与 `discover::tags` 改为引号与原始文本感知；跨源重定向保留 `Accept` 并剥离 `#fragment`；负抖动不再击穿 `Plan::floor`；`Store::read` 改为所有权许可、有界连接池与 `BEGIN DEFERRED` 快照事务；修复 GitHub `update_repo` 冲突死循环、Token CAS 与提交日期回退。
- 修复前端缺陷并将剩余隐式状态机显式化为纯模型（`arm`/`watch`/`keys`/`route`/`lang`/`dates`/`fields`）：修复 `/auth/password` 401 未登出、`FeedIcon` 仅按版本号缓存失败、手机端深链/失败文章不可见、乐观已读/星标快速连按反转、`Dropdown` 异步弹层残留与批量菜单 `Tab` 误执行、`Article`/`Opml` 重复键崩溃、`i18n` 词典非响应式与 OPML 原字节上传。

**安全**
- 升级 `serde_json` 至 `1.0.157`（修复 `RUSTSEC-2026-0650`）。

**开发**
- 清理已取证的死代码与遗留资产（无用 SVG 符号 `#i-read`/`#i-link`、废弃 `en.json` 键、`--fs-2xl`、`FolderBody.position`、未写入的 `skip_hours`/`skip_days` 读取、过时 E2E Brotli 脚手架与 `scale_tests.rs` 死分支）；重写掩盖缺陷的测试用例，新增 `i18n.test.ts`、图标/公开页配色守卫及 150+ 回归与性质测试。
- 按 `docs/design.md` §1.3 将 CI 前端 JS+CSS gzip 预算由 92 KiB 调整为 100 KiB。

## [0.2.5] - 2026-12-06

### English

**Performance**
- Add a partial unread timeline index (migration `0008_unread_timeline.sql`), cutting unread next-page pagination about 4.4x–5x (148–177µs → 34µs); cache the `ammonia` sanitizer per thread and SQLite statements via `prepare_cached`; size public HTML/RSS/Atom buffers from content; resolve public collection timestamp ties from metadata before loading bodies; and rewrite `discover::tags` HTML scanning from O(N²) to O(N), offloaded to blocking threads.
- Cache `Intl.NumberFormat` and memoize `compactCount` (>1,000x faster), index entry IDs in O(1) in `entries.ts`, collapse `spaced` CJK spacing into one regex, and add build-time `compactClasses` compression (guarded by `classes.test.ts` against `e2e/` selectors), keeping JS+CSS gzip under the 92 KiB CI budget.

**Fixed**
- Show the bottom edge and shadow of the bulk toolbar on the subscriptions page, and the bottom edge of the unsaved-changes bar; the mask under them no longer covers it.
- Make implicit state machines explicit across backend and SPA: identity-keyed `(id, created_at)` deletion tombstones prevent late PATCH/bulk resurrection and reused-ID races; `FeedEditor` sends dirty-only PATCHes and never silently resumes auto-paused feeds; `EditorOp`/`BulkOp`/`ProxyEditor`/`AddDialog` stages are mutually exclusive; refresh is tracked per scope; flash timers are generation-counted; `TokenState` parses fail-closed; `FetchSuccess` has four variants; `ScopeFilter` is explicit; and resuming a feed clears `last_error`.

**Security**
- Verify the password hash inside the login and password-change transactions (preventing TOCTOU), and verify feed identity inside ordinary-fetch and GitHub-backfill write transactions.
- Use the hostname as fallback title for untitled OPML outlines, require HTTP(S) without userinfo for Atom `xml:base`, and enforce a 10,000-bucket hard cap with a shared overflow bucket in the public rate limiter.

**Development**
- Enforce prose rules mechanically: `clippy.toml` denies `unwrap_used`/`todo`/`dbg_macro`/`unimplemented` outside tests; `src/arch_tests.rs` checks `safehttp`-only outbound HTTP, pnpm-only, Actions/Dockerfile SHA pins, contiguous migrations and README sync; frontend `purity.test.ts`, `html.test.ts` and `a11y.test.ts` guard the SPA.
- Prune redundant agent prose from `AGENTS.md` and remove `web/src/lib/model/README.md`, based on a blinded ablation evaluation.

### 中文

**性能**
- 新增未读时间线部分索引（迁移 `0008_unread_timeline.sql`），未读下一页分页提速约 4.4–5 倍（148–177µs → 34µs）；按线程缓存 `ammonia` 清洗器，并以 `prepare_cached` 缓存 SQLite 语句；公开 HTML/RSS/Atom 缓冲区按内容预估容量；公开集合同时间戳并列项先用元数据裁决再加载正文；`discover::tags` 的 HTML 扫描由 O(N²) 重写为 O(N) 并移至阻塞线程。
- 缓存 `Intl.NumberFormat` 并对 `compactCount` 做记忆化（快 1,000 倍以上）；`entries.ts` 以 O(1) 索引条目 ID；`spaced` 的 CJK 间距合并为单个正则；新增构建期 `compactClasses` 类名压缩（由 `classes.test.ts` 对照 `e2e/` 选择器校验），JS+CSS gzip 仍在 92 KiB 的 CI 预算内。

**修复**
- 订阅页批量操作栏的底边与投影、未保存修改栏的底边不再被下方的遮罩盖住。
- 将后端与 SPA 中隐含的状态机显式化：以 `(id, created_at)` 为身份的删除 tombstone，防止迟到的 PATCH/批量操作使条目复活及 ID 复用竞态；`FeedEditor` 仅发送改动字段的 PATCH，不会悄悄恢复被自动暂停的订阅；`EditorOp`/`BulkOp`/`ProxyEditor`/`AddDialog` 各阶段互斥；按范围跟踪刷新；flash 计时器带代次计数；`TokenState` 解析失败即拒绝；`FetchSuccess` 四种变体；显式 `ScopeFilter`；恢复订阅时清除 `last_error`。

**安全**
- 登录与改密事务内重新校验密码哈希（避免 TOCTOU），普通抓取与 GitHub 回填的写事务内校验订阅身份。
- 无标题 OPML 条目以主机名作为回退标题；Atom `xml:base` 须为不含 userinfo 的 HTTP(S)；公开页限速器设 10,000 桶硬上限，超出共用一个溢出桶。

**开发**
- 以机制强制文字规则：`clippy.toml` 在测试之外禁止 `unwrap_used`/`todo`/`dbg_macro`/`unimplemented`；`src/arch_tests.rs` 检查仅经 `safehttp` 发出站 HTTP、仅用 pnpm、Actions/Dockerfile SHA 固定、迁移编号连续与 README 同步；前端 `purity.test.ts`、`html.test.ts`、`a11y.test.ts` 约束 SPA。
- 依据盲测消融评估，精简 `AGENTS.md` 中的冗余提示并删除 `web/src/lib/model/README.md`。

## [0.2.4] - 2026-12-05

### English

**Performance**
- Skip re-sanitising unchanged entries during feed updates via a raw-input `source_hash` column (migration `0007`), cutting repeat sanitiser CPU and parse memory spikes.
- Bound HTML-to-text summary extraction to 64 KiB, skip loading `content_html` on public pages in `summary`/`title` mode, stream JSON Feed serialisation without cloning into `serde_json::Value`, serve embedded static assets zero-copy, load settings in one SQL query, and trim unused SQLite extensions (`FTS3`/`FTS5`/`RTREE`/etc.), `mime_guess`, `axum` features, and `reqwest` `brotli` decode windows.
- Fix a frontend DOM retention leak in toast column tracking (reclaiming >100k detached CDP nodes / ~12.7 MiB JS heap after leaving a long reader list), defer rendering the closed command palette until first open (~2,200 elements / ~4.2 MiB JS heap saved at 500 feeds), and replace O(N×M) feed-group rescans with O(N+M) buckets.

**Fixed**
- Run `PRAGMA incremental_vacuum` to completion during daily maintenance instead of stepping only a single page per run.
- Fix three frontend async races (stale mark-all across views, same-entry full-text reopen, and pending reads/errors outliving sign-out) with regression tests.

**Development**
- Merge `fmt` and `cargo-deny` into `clippy`, cache Docker Buildx layers and Playwright apt deps, move Rust CodeQL and source-Docker builds off PRs to `master`/weekly, trim fixed sleeps in the load harness while adding full-text/304/public/Linux assertions, and remove retired `designs/` and vendored `.agents/skills/prototype-first-ui/` assets.

### 中文

**性能**
- 通过原始输入哈希列 `source_hash`（迁移 `0007`）在二次抓取时跳过未变化条目的重复 HTML 清洗，显著降低稳态解析 CPU 与瞬时内存峰值。
- 限制摘要提取的 HTML 输入上限为 64 KiB；公开页在 `summary`/`title` 模式下不再查询 `content_html` 且 JSON Feed 直接借用结构体序列化；静态资源改为零拷贝返回；`Settings::load` 合并为单条 SQL 查询；裁剪未使用的 SQLite 扩展（`FTS3`/`FTS5`/`RTREE` 等）、`mime_guess`、`axum` 默认特性与 `reqwest` `brotli` 解码窗口。
- 修复前端 toast 列定位导致的 DOM 滞留泄漏（离开长列表后回收 10 万+ 游离节点与约 12.7 MiB JS 堆），延迟渲染关闭态命令面板（500 订阅下省约 2,200 元素与 4.2 MiB JS 堆），并将 O(N×M) 订阅分组改为 O(N+M) 分桶。

**修复**
- 修复每日维护中 `PRAGMA incremental_vacuum` 仅步进单页未执行完毕的问题。
- 修复 3 处前端异步竞态（跨视图全部已读、同条目重开全文抓取、登出后残留请求/错误）并补充回归单测。

**开发**
- 将 `fmt` 与 `cargo-deny` 合并入 `clippy`，共享 Docker Buildx 缓存与 Playwright 系统依赖缓存，将 Rust CodeQL 与源码镜像构建移至 `master`/每周定时，缩减负载测试固定等待并补齐全文/304/公开页/Linux 门禁断言，移除已退役的 `designs/` 与内置 `.agents/skills/prototype-first-ui/` 目录。

## [0.2.3] - 2026-12-05

### English

**Performance**
- Much lower peak memory. In a new load test that mimics a day of use (120 feeds on 40 hosts through a SOCKS5 proxy, icons, full text, the public page, a second round of updates, signing in again), the peak resident set fell from about 76 MiB to under 30 MiB:
  - one runtime thread and at most two worker threads instead of one per CPU, each of which kept its own high-water mark;
  - parsing a feed, extracting full text and hashing a password run one at a time, and a worker thread returns its memory after every job;
  - a parsed feed frees its raw bytes before its entries are sanitised, and full-text extraction drops scripts, styles and inline SVG before building the page;
  - full-text pages are read up to 4 MiB, the site page searched for an icon up to 256 KiB and an icon up to 128 KiB, instead of up to `FETCH_MAX_BODY` first;
  - two read connections to the database with a smaller page cache;
  - the binary is built for size (about 10 MB instead of 12.9 MB), with the same fetch and parse times in the load test;
  - no idle HTTP connections are kept between fetches.

**Changed**
- `FETCH_CONCURRENCY` defaults to 4 instead of 8. Feeds are parsed one at a time, so more concurrent downloads only left more bodies waiting in memory; a full refresh takes as long as before.
- `PASSWORD_HASH=standard` now uses Argon2id with 7 MiB and 5 passes (OWASP's lowest-memory equivalent of the former 19 MiB and 2 passes). An existing password is rehashed at the next sign-in.

**Fixed**
- When a feed changed, about half of its entries with images were counted as updated and rewritten although nothing in them had changed: the sanitiser wrote the two attributes it adds to an image in a random order. The order is fixed now, so the same entry always sanitises to the same HTML.

**Development**
- The browser tests (Chromium, Firefox, WebKit) are a required check: every test starts its own instance, so they run in parallel, one job per engine. The load test (`mise run load`, three runs in CI) fails when the median peak memory is above 30 MiB or the median cold start above 300 ms; see `e2e/README.md`. Pull requests are built with the release profile, so these budgets measure the binary that ships.

### 中文

**性能**
- 峰值内存大幅下降。新增的负载测试模拟一天的使用（120 个订阅分布在 40 个主机、经 SOCKS5 代理抓取，网站图标、全文、公开页、第二轮更新、重新登录），峰值常驻内存从约 76 MiB 降到 30 MiB 以下：
  - 一个运行时线程加最多两个工作线程，不再每个 CPU 一个线程、各自停在自己的高水位；
  - 解析订阅、抽取全文和计算密码哈希一次只运行一个，工作线程每做完一个任务就归还内存；
  - 解析订阅时先释放原始正文再清洗条目；全文抽取在建立网页结构前先去掉脚本、样式和内联 SVG；
  - 全文网页最多读 4 MiB，找图标时网站首页最多读 256 KiB、图标最多 128 KiB，不再先读到 `FETCH_MAX_BODY` 为止；
  - 数据库只读连接减为两个，页缓存更小；
  - 二进制按体积优化（约 10 MB，原为 12.9 MB），负载测试中抓取与解析耗时不变；
  - 两次抓取之间不再保留空闲的 HTTP 连接。

**变更**
- `FETCH_CONCURRENCY` 默认值由 8 改为 4。订阅一次只解析一个，更多并发下载只是让更多正文在内存里排队；全部刷新的耗时与之前相同。
- `PASSWORD_HASH=standard` 改用 7 MiB、5 轮的 Argon2id（OWASP 推荐的等价配置中内存最小的一个，原为 19 MiB、2 轮）。已有密码在下次登录时重新哈希。

**修复**
- 订阅有更新时，其中约一半带图片的条目会被算作「已更新」并重写，实际内容并没有变：清洗程序给图片加的两个属性顺序是随机的。现在顺序固定，同一条目每次清洗得到的 HTML 都相同。

**开发**
- 浏览器测试（Chromium、Firefox、WebKit）成为必需检查：每个测试启动自己的实例，因此可以并行，每个引擎一个作业。负载测试（`mise run load`，CI 中连跑三次）在峰值内存中位数超过 30 MiB 或冷启动中位数超过 300 ms 时失败，见 `e2e/README.md`。PR 也用 release 配置构建，预算衡量的就是实际发布的二进制。

## [0.2.2] - 2026-12-04

### English

**Changed**
- Reader sidebar: theme and settings are icon buttons at the top, beside "Add feed". The bottom of the sidebar shows only the problems link, when a feed has one, and the reader no longer carries the "Powered by" credit (the settings navigation, sign-in and public pages keep it).
- Settings on a phone: "Back to reading" on the list of sections sits where the "Settings" back link of a section does and looks the same, so only its words change between the two levels; the large title lines up with the cards.

### 中文

**变更**
- 阅读侧栏：主题和设置改为顶部的图标按钮，在「添加订阅」旁边。侧栏底部只在有订阅异常时显示异常链接；阅读器里不再显示「Powered by」署名（设置导航、登录页和公开页保留）。
- 手机上的设置：分区列表顶部的「返回阅读」与分区页的「设置」返回链接位置相同、样式相同，两级之间切换时只有文字变化；大标题与卡片左缘对齐。

## [0.2.1] - 2026-12-04

### English

**Changed**
- Reader: the article title is lighter (one size smaller, semibold; very long titles one size smaller again). Rows without a summary are as tall as their title instead of leaving an empty band, and a summary that only repeats the title is not shown. Settings, problems and the theme stay at the bottom of the sidebar however many feeds there are.
- Dark theme: the primary button and destructive confirm buttons are dimmer, and the selected item of a segmented control is now lighter than its track.
- Touch screens: "Unread / All" in the reader is 44px tall like the other controls in its bar; settings tabs, feed and folder names, "Show password" and the public page links have 44px targets.
- A feed or folder's name and status open the list instead of a second header row; an empty feed that cannot fetch says why and offers "Fetch now" or "Resume". Starred, empty and first-fetch lists have their own messages.
- Focus mode has one way out: the focus button, shown pressed.
- Settings: when a part of the shared data cannot be read (for example the proxies), only the sections that need it show an error with "Retry"; the rest of the app keeps working. Unknown server errors are shown in the interface language with the original text as a note. Batch unsubscribe confirms in place. Empty feeds, proxies and public feeds pages have empty states; the fetch interval is "Adaptive / Fixed"; one set of terms across settings.
- Sign-in and setup: the card no longer moves when an error appears, errors sit under their field, and the rate-limit message counts down. Public pages say their times are UTC and use the app's dark colours.
- Times and counts: list rows always show the clock time under their day; counts read the same in the list header and the sidebar (e.g. "12.3K"); Chinese text has a space before and after numbers.

**Fixed**
- A long feed name no longer pushes the phone article view past the screen, and the author no longer squeezes the feed name to nothing on a public page on a phone.
- List summaries no longer show the top of a third line, and a two-line title no longer cuts its summary mid-sentence without an ellipsis.
- A paused feed shows its last error; a stale server error no longer stays beside a new one on setup and sign-in.
- Nothing shifts when the "Problems" badge appears, when a public page is created, or when the list finishes loading; long folder and member names stay on one line.
- Empty folders have no expand arrow; tooltips no longer cover nearby controls; toasts appear under the column the action came from; keyboard shortcuts tell "Shift+A" from "g then u".

### 中文

**变更**
- 阅读器：文章标题更轻（小一号、半粗，特别长的标题再小一号）。没有摘要的行高度只到标题为止，不再留出一段空白；摘要只是重复标题时不再显示。无论有多少订阅，设置、异常和主题都固定在侧栏底部。
- 暗色主题：主按钮和危险操作的确认按钮调暗；分段控件的选中项改为比轨道亮。
- 触屏：阅读器的「未读 / 全部」和同一栏其他控件一样高 44px；设置分区标签、订阅和文件夹名称、「显示密码」、公开页链接都有 44px 的点按区域。
- 订阅或文件夹的名称和状态放在列表开头，不再占第二行列表栏；抓取不了的空订阅会写明原因，并给出「立即抓取」或「恢复抓取」。星标、空列表、等待首次抓取各有自己的说明。
- 专注模式只有一个出口：专注按钮，开启时显示为按下。
- 设置：共享数据中某一部分读不到（例如代理）时，只有用到它的分区显示错误和「重试」，应用其余部分照常。未知的服务端错误用界面语言显示，原文作为附注。批量退订改为原地确认。订阅、代理、公开的订阅为空时有空状态；抓取间隔改为「自适应 / 固定间隔」；设置各页使用统一的术语。
- 登录与初始化：出错时卡片不再移动，错误显示在对应字段下，限流提示会倒数。公开页面标明时间是 UTC，暗色与应用一致。
- 时间与计数：列表行一律显示钟点（日期在分组标题里）；列表头和侧栏的计数格式一致（例如「1.2 万」）；中文与数字之间加空格。

**修复**
- 手机上的文章页不再被长订阅名撑出屏幕；手机上的公开页面里，作者名不再把订阅名挤没。
- 列表摘要不再露出第三行的字头；两行标题时摘要不再在半句处截断且没有省略号。
- 已暂停的订阅会显示最后一次错误；初始化和登录页不再同时留着上一次的服务端错误。
- 「异常」角标出现、公开页面创建、列表加载完成时，周围的东西都不再移动；长文件夹名和成员名保持单行。
- 空文件夹不再显示展开箭头；提示气泡不再盖住旁边的控件；toast 显示在动作所在的那一栏下方；快捷键里能分清「Shift+A」和「g 然后 u」。

## [0.2.0] - 2026-12-02

### English

**Changed**
- Feeds page: each row's state and the time of its last successful fetch are now two aligned columns ("OK", "Failed 3 times", "Paused"; "12 minutes ago"). The line under the name keeps the host, the reason when something is wrong and settings that differ from the defaults. On a phone the second line is the state and the time.
- Segmented controls ("Unread / All", the Feeds filter, the theme): the selected item is a lighter raised pill instead of a dark outline. On touch screens the one in the list bar keeps its desktop size (each item still has a 44px target), and the browser's grey tap highlight no longer covers buttons.

**Fixed**
- Opening or closing a sidebar folder no longer makes the scrollbar flash and shrink frame by frame: it shows once, at its final size, when the folder has opened.

### 中文

**变更**
- 订阅页：每一行的状态和上次成功抓取的时间改为两列对齐（「正常」「出错 3 次」「已暂停」；「12分钟前」）。名称下面一行保留主机名、出错原因和与默认值不同的设置。手机上第二行是状态和时间。
- 分段控件（「未读 / 全部」、订阅筛选、主题）：选中项改为更轻的浮起样式，不再用深色描边。触屏上列表栏里的分段控件保持桌面尺寸（每一项仍有 44px 的点按区域），点按按钮时不再盖上浏览器的灰色高亮。

**修复**
- 展开或折叠侧栏文件夹时，滚动条不再闪现并逐帧缩小：等文件夹展开完成后，以最终大小出现一次。

## [0.1.9] - 2026-12-02

### English

**Added**
- Changes to the General settings and to the Public page that were not saved are no longer lost when another section is opened. They are on screen again when the section is opened next, still unsaved, and meanwhile the section's row in the settings navigation says "Unsaved". The browser asks before a page with unsaved settings is closed or reloaded. Signing out drops them.
- A proxy's stored password can be removed: "Clear password" beside the password box of a proxy that has one. It is removed when the form is saved, and "Undo" or "Cancel" takes the request back. Before, a password could only be replaced.

**Changed**
- Renaming a folder no longer makes its row 4px taller: the editor's field and buttons are the size of the row's own actions.

### 中文

**新增**
- 「通用」和「公开页面」里没有保存的修改，不再因为打开别的分区而丢失：回到该分区时修改还在，仍然是未保存；期间设置导航里这个分区的行尾写着「未保存」。有未保存的设置时关闭或刷新页面，浏览器会先询问。退出登录会清空这些修改。
- 可以清除代理已保存的密码：编辑设置过密码的代理时，密码框旁边有「清除密码」。保存表单时才真正清除，「撤销」或「取消」可以收回。此前密码只能替换，不能去掉。

**变更**
- 重命名文件夹时这一行不再变高 4px：编辑框和按钮与行内操作同一尺寸。

## [0.1.8] - 2026-12-02

### English

**Added**
- An article that is still loading shows its source, title and time at once, with a skeleton where the text will be. One that cannot be loaded says why above the summary from the list, with "Try again". Before, a slow article looked empty and a failed one stayed empty.
- The Public page, General and GitHub settings say when their data cannot be read, in the place of what is missing and with "Try again". Before, a toast passed by over an editable form of defaults. The Public page shows a skeleton until its settings arrive.

**Fixed**
- "Discard changes" on the General page divided the default fetch interval by 60 (60 minutes became 1) and left the page marked as unsaved.
- Reloading the page on an open article that the list does not hold (a read article in "Unread") showed "Pick an article to start reading" until the article arrived.
- A full-text failure caused by the network ended its message with two full stops.
- Pressing a form's button right after leaving a field with a mistake in it (Save after emptying the address of a feed, Sign in with the user name missing) did nothing the first time: the error appeared under the field on mouse-down and moved the button from under the pointer. The field is now checked after the press.
- Refreshing a feed and moving to another feed or folder before the refresh finished put the first feed's articles under the second one's title. "Mark all as read" then marked the wrong feed, with the other one's count on the button.
- An article never appeared when the highlight was moved with `n` / `p` while it was still loading.
- Fetching an article's full text and opening the next article left that article's "Full text" button busy until the first fetch finished.
- Confirming "Mark all as read" again while it was running (`Shift+A` twice, quickly) sent the request twice.
- Marking an article read or unread twice in a row could leave the unread count off by one when the first change failed.
- A session that expired while the "Add subscription" dialog was open brought the dialog back after signing in again. An expired session during start-up showed an error page instead of the sign-in page.
- "Retry" under a list that failed to load also fetched the feed; it now only loads the list.
- On the Feeds page, a bulk action also changed picked feeds that the search, the folder filter or the "Problems" tab had hidden. Only feeds on screen stay picked.
- Opening "Problem feeds" or a feed's editor from the command palette did nothing while the Feeds page was already open.
- "Subscribe again" after unsubscribing lost the feed's full-text setting, User-Agent and paused state.
- Saving one feed's editor closed the editor of another feed opened in the meantime.
- A "Test fetch" result was shown for a form that had been changed while the test ran.
- A proxy could not be deleted after its last feed was moved to another network until the page was reloaded: the proxy page kept the old "used by" count. A proxy's test result also survived editing the proxy.
- A site search closed with Esc could put its candidates into the next "Add subscription" dialog. A newly added GitHub repository stayed at "waiting for the first fetch" until the page was reloaded.
- The backup result did not show the file name.
- The public page settings showed "unsaved changes" after a feed was unticked and ticked again.
- The theme control on the General page did not follow a theme change made from the command palette; picking two languages quickly could leave the interface in the first one.
- An OPML import could show a success and a failure notice at once.
- Signing out while offline showed the sign-in page although the session was still alive.
- On a phone, opening a settings section directly (a reload, a bookmark) drew a focus ring around the page title.
- Moving a folder up or down was two requests, one position each; if the second failed, the list was left half moved, with two folders at the same position. The order is now saved in one request (`PUT /api/v1/folders/order`), all of it or none; the list moves at once and goes back if the order cannot be saved.
- On the Feeds page, a feed in the "Problems" tab vanished from the list the moment it recovered (after a refresh, or when resumed), taking its row, its result and its tick with it. It now keeps its row, showing that it is fine, until the tab or a filter changes; the number on the tab is still live.
- Saving an empty name while renaming a folder closed the editor as if it had been cancelled. The field now says a name is needed and keeps the focus.

**Changed**
- The interface follows one set of design tokens (prototype round 12). Every control has the same hover and pressed tone, controls in one row are the same height, and a state changes colour at once: only what moves or appears is animated. The spring on switches and the rise-and-scale of dialogs, menus, toasts and the bulk bar are gone.
- The toolbars of the list and of the article stay put and only the content under them scrolls; they no longer blur what is behind them. On a phone, the page itself no longer scrolls behind an open article.
- A settings page's actions sit at the top right of its heading. The save bar is a plain line at the end of the page until something is unsaved; then it floats.
- Secondary text in the dark theme is slightly lighter, so it keeps a contrast of 4.68:1 on selected and hovered rows (was 4.35:1).
- The frontend's state transitions are plain TypeScript models with unit tests (`pnpm test`, run in CI), and a test holds the stylesheets to the design tokens. The bundle is 2 KiB smaller than in 0.1.7, although it gained these states: components list the attributes they pass on instead of spreading them.
- The flows that are checked by hand before a release (setup, adding a feed, reading with the keyboard, forms, folder order, phone width, signing in) are also Playwright tests against the real binary in Chromium, Firefox and WebKit (`e2e/`). They run on demand, not on every change.

### 中文

**新增**
- 文章还在加载时，立即显示来源、标题和时间，正文位置是骨架屏；加载失败时，在列表摘要上方说明原因并提供「重试」。之前加载慢的文章看起来是空的，加载失败的文章一直是空的。
- 「公开页面」「通用」「GitHub」读取不到数据时，在缺少内容的位置说明原因并提供「重试」；之前只弹出一条提示，页面上是一张填着默认值、可以编辑的表单。「公开页面」在设置到达前显示骨架屏。

**修复**
- 「通用」页的「放弃修改」会把默认抓取间隔再除以 60（60 分钟变成 1），页面还一直显示「有未保存的修改」。
- 打开着一篇列表里没有的文章时刷新页面（例如「未读」里的一篇已读文章），文章到达前显示的是「选择一篇文章开始阅读」。
- 因网络原因抓取全文失败时，说明文字末尾有两个句号。
- 刚离开一个填错的字段就去点表单的按钮（清空订阅地址后点「保存」、没填用户名就点「登录」），第一次点击没有反应：错误提示在鼠标按下时出现在字段下方，把按钮从指针下面挤走了。现在等这次点击结束后再校验这个字段。
- 在某个订阅里点刷新后、刷新完成前切到另一个订阅或文件夹，前一个订阅的文章会显示在后一个的标题下面；这时「全部标为已读」会标错订阅，按钮上的数字却是另一个订阅的。
- 文章还在加载时用 `n` / `p` 移动高亮，这篇文章就再也加载不出来。
- 抓取全文后立刻打开下一篇，下一篇的「全文」按钮会一直转圈，直到上一篇抓完。
- 「全部标为已读」执行期间再次确认（快速按两次 `Shift+A`）会发出两次请求。
- 连续两次切换同一篇文章的已读状态，第一次失败时未读计数可能差 1。
- 「添加订阅」对话框打开时会话过期，重新登录后对话框会自己弹出来；启动过程中会话过期显示的是错误页而不是登录页。
- 列表加载失败后的「重试」会顺带抓取一次订阅，现在只重新加载列表。
- 订阅页的批量操作会改到已被搜索、文件夹筛选或「异常」标签隐藏的已选订阅。现在只有屏幕上的订阅保持选中。
- 订阅页已经打开时，从命令面板进入「异常订阅」或某个订阅的编辑器没有反应。
- 退订后的「重新订阅」会丢失该订阅的自动全文、User-Agent 和暂停状态。
- 保存一个订阅的编辑器，会把这期间打开的另一个订阅的编辑器关掉。
- 「测试抓取」进行中修改了表单，结果仍被当作当前表单的结果显示。
- 把代理的最后一个订阅改用别的网络后，不刷新页面就无法删除这个代理：代理页还显示旧的「N 个订阅使用」。编辑代理后，旧的测试结果也不会清掉。
- 用 Esc 关掉还在查找中的「添加订阅」对话框，查到的候选会出现在下一次打开的对话框里；新添加的 GitHub 仓库在刷新页面前一直显示「等待首次抓取」。
- 备份完成后没有显示备份文件名。
- 公开页面设置里把一个订阅取消勾选再勾回去，会显示「有未保存的修改」。
- 「通用」页的主题选项不会跟随命令面板里切换的主题；连续快速切换两种语言，界面可能停在先选的那一种。
- OPML 导入可能同时显示成功和失败两条提示。
- 离线时退出登录会显示登录页，而会话其实还在。
- 手机上直接打开某个设置分区（刷新页面、从书签进入）时，页面标题会被画上一圈焦点框。
- 上移或下移文件夹原来是两次请求、各改一个位置；第二次失败时列表停在换了一半的状态，两个文件夹位置相同。现在整个顺序用一次请求保存（`PUT /api/v1/folders/order`），要么全部生效要么都不变；列表立即移动，保存不了就回到原来的顺序。
- 订阅页的「异常」标签下，订阅一恢复正常（刷新成功或恢复抓取）整行立刻消失，这一行的结果和勾选也跟着没了。现在这一行留在原位并显示为正常，直到切换标签或改动筛选；标签上的数字仍然是实时的。
- 重命名文件夹时保存空名称，编辑框会像取消一样关掉。现在输入框提示需要填写名称，焦点留在输入框里。

**变更**
- 界面统一到一套设计令牌（原型第十二版）：所有控件的悬停和按下色调一致，同一行的控件高度一致，状态变化立即换色，只有移动或出现的东西才有动效。开关的回弹，以及对话框、菜单、提示条和批量栏的上浮缩放都去掉了。
- 列表和文章的工具栏固定不动，只有下面的内容滚动，工具栏不再对背后内容做模糊。手机上打开文章时，页面本身不再跟着滚动。
- 设置页的操作按钮固定在页面标题的右上角。没有未保存修改时，保存条是页面末尾的普通一行；有修改时才浮起。
- 暗色主题的次要文字略微调亮，在选中行和悬停行上的对比度保持在 4.68:1（原为 4.35:1）。
- 前端的状态迁移改为纯 TypeScript 模型并带单元测试（`pnpm test`，CI 中运行），另有一组测试约束样式表只使用设计令牌。虽然多了上面这些状态，包体比 0.1.7 小 2 KiB：组件改为逐个列出要透传的属性，不再整体展开。
- 发版前人工核对的流程（初始化、添加订阅、键盘阅读、表单、文件夹排序、手机宽度、登录）另有一套 Playwright 测试，对真实二进制在 Chromium、Firefox、WebKit 上运行（`e2e/`）。按需运行，不随每次提交执行。

## [0.1.7] - 2026-12-01

### English

**Added**
- Articles on the public page open on a page of their own inside NanoRSS (`/p/<slug>/<time>-<id>`), laid out like the app's reader: source, title, author, time and the original's host, the content, then "Previous" / "Next" cards for the neighbouring articles. Before, a title left the site for the original in the same tab, where the source's own navigation looked nothing like the reader's. A page that shows titles only keeps linking titles to the original.
- A centred "Powered by NanoRSS" footer at the bottom of every page: the public page, the reader's sidebar, the settings navigation and the sign-in and setup pages. It replaces the credit that only the General settings page had.

**Changed**
- Links on the public page that leave NanoRSS (original articles, source sites, links in the content, attachments) open in a new tab.

### 中文

**新增**
- 公开页面的文章现在在 NanoRSS 内打开自己的阅读页（`/p/<地址>/<时间>-<标识>`），布局与管理端阅读器一致：来源、标题、作者、时间和原文域名、正文，底部是相邻文章的「上一篇 / 下一篇」卡片。之前点标题会在同一标签页跳到原文网站，看到的是原站自己的导航，和阅读器完全不同。只显示标题的公开页仍然直接链接到原文。
- 所有页面底部居中显示「Powered by NanoRSS」：公开页面、阅读侧栏、设置导航，以及登录和初始化页面。它取代了原来只出现在「通用」设置页的署名。

**变更**
- 公开页面上离开 NanoRSS 的链接（原文、来源站点、正文里的链接、附件）改为在新标签页打开。

## [0.1.6] - 2026-12-01

### English

**Fixed**
- The proxy list counted only the subscriptions picked to use a proxy, so the default proxy showed "Used by 0 feeds" while every subscription following the default went through it. The default proxy now counts those subscriptions too.
- When confirming "Mark all as read", the Unread/All switch behind the Cancel and confirm buttons showed through above and below them.
- "Edit feed" in a feed's article list opened the editor but left the page at the top of the subscription list, so a feed further down looked as if nothing had happened. The page now scrolls to the open editor.

### 中文

**修复**
- 代理列表只统计单独指定了该代理的订阅，所以即使所有订阅都跟随默认代理、实际都经由它抓取，默认代理仍显示「0 个订阅使用」。现在默认代理的计数也包含跟随默认的订阅。
- 确认「全部标为已读」时，「取消」和确认按钮后面的「未读 / 全部」切换框会从按钮上下边缘露出来。
- 在订阅的文章列表里点「编辑订阅」时，编辑器虽然打开了，页面却停在订阅列表顶部，位置靠下的订阅看起来像没有反应。现在页面会滚动到打开的编辑器。

## [0.1.5] - 2026-12-01

### English

**Added**
- The `User-Agent` NanoRSS fetches with can be set, for sites that refuse the default: globally under Settings → General → Fetching, and per subscription in its editor. A subscription follows the global setting unless it names its own, which is then also used for its site icon and full text. Values are limited to 512 printable ASCII characters. It cannot be set in bulk.
- "Test fetch" in a subscription's editor fetches once with the address, network and `User-Agent` as the form has them, without saving anything, and says whether the site answered with a feed (`POST /feeds/{id}/test`).
- Errors with a known cause come with one sentence on what to try, in the subscription's editor: HTTP 403 (a firewall, so another network or `User-Agent`), and the SOCKS reply "address type not supported" (the proxy could not resolve the host name).

**Changed**
- The default `User-Agent` is now `NanoRSS/<version> (+https://github.com/DejavuMoe/NanoRSS)`, so site owners can see where the requests come from. It was `NanoRSS/<version>`.
- The bulk toolbar on the subscriptions page is one row: the count, then quiet actions in three groups (organise, fetching, remove), with clearer labels. Pause and Resume are dimmed when no picked subscription could use them. Picked rows are tinted more lightly.
- Rows of the article list all have the same height, whatever the length of the title and summary.
- On desktop a subscription's row keeps its status on one line: a long error is cut with an ellipsis and shown in full in the editor.

**Fixed**
- A subscription's status no longer stays stale after an action the server carries out on its own time. "Refresh all", a bulk refresh, resuming or re-routing subscriptions, a changed address and an OPML import now update each row as its fetch finishes, without reloading the page.
- Resuming a paused subscription no longer answers "this feed is being fetched" and leaves the old status: the interface waits for the fetch the server starts and shows its result.
- Subscriptions that are failing are tried again at once when the default network changes or a proxy is edited, instead of sitting out their back-off of up to six hours.
- Opening a subscription's editor by its link (`/settings/feeds?edit=<id>`, which is also where "Edit" in a feed's article list leads) showed a blank page.
- The Folders page showed an empty bordered box once the last folder was deleted. It now says there are no folders yet.

### 中文

**新增**
- 抓取时使用的 `User-Agent` 可以自定义，用于应对拒绝默认 UA 的站点：全局的在「设置 → 通用 → 抓取」，单个订阅的在它的编辑面板。订阅默认跟随全局设置；单独设置后，该订阅的网站图标和全文抓取也使用它。取值限制为最多 512 个可打印 ASCII 字符。不支持批量设置。
- 订阅编辑面板新增「测试抓取」：按表单里当前填写的地址、网络和 `User-Agent` 抓取一次，不保存任何设置，并说明站点是否返回了有效的 Feed（`POST /feeds/{id}/test`）。
- 原因明确的错误会在订阅的编辑面板里附一句处理建议：HTTP 403（站点防火墙拦截，可换网络或 `User-Agent`），以及 SOCKS 返回的「address type not supported」（代理没能解析域名）。

**变更**
- 默认 `User-Agent` 改为 `NanoRSS/<版本> (+https://github.com/DejavuMoe/NanoRSS)`，站长可以据此查到请求来源。此前是 `NanoRSS/<版本>`。
- 订阅页的批量操作栏改为一行：先是已选数量，然后是分成三组（整理、抓取、移除）的弱化按钮，文案更明确。选中的订阅都用不上「暂停抓取」或「恢复抓取」时，对应按钮变灰。选中行的底色更浅。
- 文章列表每一行高度相同，不再随标题和摘要的长短变化。
- 桌面端订阅行的状态固定为一行：较长的错误信息以省略号截断，完整内容在编辑面板里显示。

**修复**
- 由服务器在后台执行的操作完成后，订阅状态不再停留在旧值。「全部刷新」、批量刷新、恢复抓取、修改网络、修改订阅地址和导入 OPML 之后，每个订阅抓取完成时所在的行会自动更新，不需要刷新页面。
- 恢复已暂停的订阅时，不再提示「这个订阅正在抓取」并停留在旧状态：界面会等服务器发起的那次抓取结束，然后显示结果。
- 修改默认网络或编辑代理后，出错中的订阅会立即重试，不再等最长 6 小时的退避时间。
- 通过链接直接打开某个订阅的编辑面板（`/settings/feeds?edit=<id>`，订阅文章列表里的「编辑」也是跳到这里）时页面空白。
- 删除最后一个文件夹后，「文件夹」页会留下一个空的边框。现在显示「还没有文件夹」。

## [0.1.4] - 2026-12-01

### English

**Added**
- Subscriptions can be managed in bulk: tick rows (or a whole folder), then move them to a folder, change their network, pause, resume, refresh or unsubscribe. Unsubscribing from several at once lists them first, and asks for the number to be typed from ten up.
- The subscriptions page folds folders, filters by folder, and the Folders page links to each folder's subscriptions.
- A subscription's address can be edited. The new address is fetched right away and the articles already stored stay.
- The public page has a "Publish feeds" switch. Off, the RSS, Atom and JSON Feed addresses return 404 and the page no longer lists them.
- "Uncategorized" on the public page settings has a select-all checkbox.
- OPML files can be dropped onto the import area.
- Settings → General links the version to its GitHub release and credits the project.
- Full text for feeds that only send summaries. By default the feed's own content is used; while reading, the Full text button (or `d`) fetches the article's page and shows its text, and pressing it again goes back to what the feed sent. A subscription can also be set to fetch the full text of every new article. Pages are fetched over the subscription's own network setting and sanitized like feed content.
- Subscriptions show their site's icon. The server fetches it over the same route as the feed (its proxy included) and serves it itself, so the browser never contacts the source site. Switch it off under Settings → General → Fetching.

**Changed**
- Every confirmation now happens in place: Cancel and Confirm appear where the button was, nothing else in the row moves, and a double click cannot confirm. The confirmation popover is gone.
- Results are shown where the action was taken (in the row, under the page title, next to the setting) instead of in a toast. Toasts remain for results that have no place on screen.
- The article list loads the next page by itself once its end has stayed in view for a moment, without moving the rows on screen.
- Subscription rows are shorter: name, site and health, then only the settings that differ from the defaults.
- A feed's or folder's article list puts the name on a row of its own, so long names no longer squeeze the buttons. In a feed there is one refresh button (fetch now, then reload).
- The dark theme is a softer graphite instead of near black, with dimmer reading text.
- Next and previous article at the end of an article, and on phones, read left to right.
- Controls that share a row share a height.
- Memory no longer climbs with every refresh. Threads that go idle after a burst (the async workers and the database writer) now hand their freed memory back, which the allocator otherwise only does when a thread allocates again. With 200 feeds re-parsed five times, resident memory at rest went from 60 MiB and rising to a steady 23 MiB.

**Fixed**
- The groups on the public page settings were stuck together without spacing.

### 中文

**新增**
- 订阅可以批量管理：勾选若干行（或整个文件夹）后，可以移动到文件夹、修改网络、暂停、恢复、刷新或退订。一次退订多个时会先列出名单，10 个及以上还需要输入数量。
- 订阅页的文件夹分组可以折叠，可以按文件夹筛选；「文件夹」页每行可以直接跳到该文件夹的订阅。
- 可以修改订阅地址。保存后立即从新地址抓取，已有文章保留。
- 公开页面新增「提供订阅源」开关。关闭后 RSS、Atom、JSON Feed 地址返回 404，页面上也不再列出它们。
- 公开页面设置里的「未分类」有了全选框。
- OPML 文件可以直接拖到导入区域。
- 「设置 → 通用」的版本号链接到对应的 GitHub Release，并增加了项目署名。
- 为只提供摘要的 Feed 提供全文。默认使用 Feed 自带的内容；阅读时点「全文」（或按 `d`）会抓取文章网页并显示正文，再按一次回到 Feed 原文。也可以为某个订阅开启「自动抓取全文」，每篇新文章都自动抓取。网页按该订阅的网络设置获取，并与 Feed 内容经过同样的清洗。
- 订阅显示来源网站的图标。图标由服务器按该订阅的网络设置（含代理）获取并自己提供，浏览器不会访问来源网站。可在「设置 → 通用 → 抓取」中关闭。

**变更**
- 所有确认都改为原地确认：「取消」和「确认」出现在原按钮的位置，同一行其他内容不动，双击不会误确认。确认浮层已移除。
- 操作结果显示在操作发生的位置（行内、页面标题下、设置项旁），不再用提示条。提示条只用于结果不在当前画面里的情况。
- 文章列表滑到底并停留片刻后自动加载下一页，屏幕上已有的行不会移动。
- 订阅行更简洁：名称、站点和状态，之后只列出与默认不同的设置。
- 订阅或文件夹的文章列表把名称单独放一行，长名称不再挤压按钮；订阅里只保留一个刷新按钮（立即抓取并刷新列表）。
- 暗色主题由接近纯黑改为更柔和的石墨灰，正文文字更暗一级。
- 文章末尾和手机端的上一篇、下一篇改为左右方向。
- 同一行里的控件高度一致。
- 内存不再随每轮刷新不断上涨。突发之后转入空闲的线程（异步工作线程和数据库写线程）现在会主动归还已释放的内存；此前分配器只在线程再次分配时才回收。200 个订阅重复解析五轮后，静止时的常驻内存从 60 MiB 且持续上涨变为稳定在 23 MiB。

**修复**
- 公开页面设置里的各个分组贴在一起，没有间距。

## [0.1.3] - 2026-12-01

### English

**Changed**
- New brand mark: a geometric lowercase **n** arching over a dot (n for Nano; the arch is a single feed wave, the dot is the source and the unread mark). It replaces the generic RSS icon in the favicon, the sidebar, the sign-in and setup pages and the empty reader, and the favicon switches to a light tile in a dark browser theme.

### 中文

**变更**
- 新品牌标志：几何小写 **n** 的拱形罩住一个实心点（n 取自 Nano；拱形是一道订阅信号波，实心点是信号源，也是未读点）。favicon、侧栏、登录与初始化页、阅读器空状态都换成新标志，不再使用通用 RSS 图标；浏览器为暗色主题时 favicon 改用浅色方块。

## [0.1.2] - 2026-12-01

### English

**Changed**
- Password hashing now uses Argon2id with 19 MiB and two passes by default (one of the OWASP-recommended settings) instead of 64 MiB and three passes, so a login no longer needs a 64 MiB burst of memory. Set `NANORSS_PASSWORD_HASH=strong` to keep the previous cost. Stored passwords are converted at the next login; that one login still uses the old cost. Hashing strength no longer depends on how much memory the machine has.
- The `compose.yaml` template is simpler: data lives in a bind-mounted `./data` instead of a named volume, the image is pinned to the release, and the YAML anchor and the `volumes:` / `secrets:` blocks are gone. A running deployment needs no change. To move to the new template, copy the data out of the volume first: `docker run --rm -v <project>_nanorss-data:/from -v "$PWD/data":/to busybox cp -a /from/. /to/`.
- The README shows how to run behind Caddy or nginx on the host, and has screenshots.

**Fixed**
- Summaries no longer run paragraphs together ("…the end.Next paragraph…") when a feed's HTML has no whitespace between blocks. Entries stored before the upgrade keep their old summary.

**Development**
- CodeQL code scanning for Rust, TypeScript and the workflows, on pull requests, `master` and weekly. Dependabot alerts and security updates and private vulnerability reporting are switched on for the repository.

### 中文

**变更**
- 密码哈希默认改为 Argon2id 19 MiB、2 轮（OWASP 推荐配置之一），原为 64 MiB、3 轮，登录时不再需要瞬时占用 64 MiB 内存。设置 `NANORSS_PASSWORD_HASH=strong` 可保留原来的强度。已保存的密码在下次登录时自动转换，那一次登录仍按旧强度计算。哈希强度不再随机器内存大小自动变化。
- `compose.yaml` 模板更简单：数据放在绑定挂载的 `./data` 目录，不再使用命名卷；镜像固定为发布版本；去掉了 YAML 锚点以及 `volumes:` / `secrets:` 块。正在运行的部署不需要改动。要换用新模板，先把数据从卷里复制出来：`docker run --rm -v <项目名>_nanorss-data:/from -v "$PWD/data":/to busybox cp -a /from/. /to/`。
- README 新增宿主机 Caddy / nginx 反向代理示例和界面截图。

**修复**
- 源的 HTML 在段落之间没有空白时，摘要不再把相邻段落的文字连在一起（如“…the end.Next paragraph…”）。升级前已入库的条目保留原来的摘要。

**开发**
- 新增 CodeQL 代码扫描，覆盖 Rust、TypeScript 和 workflow，在 PR、`master` 推送和每周定时运行。仓库已开启 Dependabot 告警与安全更新、私密漏洞报告。

## [0.1.1] - 2026-12-01

### English

**Performance**
- Much lower memory use: freed memory is now returned to the system right away instead of staying resident after password hashing and fetch bursts. With 500 feeds and about 28,000 entries, resident memory 60 s after a full refresh dropped from 139 MiB to 31 MiB, and an idle empty instance from 18 MiB to 10 MiB. Set `MIMALLOC_PURGE_DELAY` / `MIMALLOC_ARENA_EAGER_COMMIT` to override.
- A feed whose body has not changed since the last fetch (servers without `ETag` / `Last-Modified`) is treated like `304 Not Modified`: no parsing, sanitising or database writes.
- The web interface is served precompressed (brotli or gzip, chosen by `Accept-Encoding`): about 76 KiB instead of 295 KiB on first load, with no compression work at run time.

**Changed**
- Builds from `master` report their commit in the version (`0.1.1+abc1234`), so an `edge` image can be told apart from a release in Settings → System.

**Fixed**
- GitHub repository **Tags** sources could not be subscribed: GitHub's `tags.atom` has an empty `<content>` in every entry, which the parser rejected as "missing text". Empty Atom text elements (including empty CDATA) are now ignored instead. Feeds that parse cleanly are left untouched, and the clean-up runs in linear time.
- Many feeds on one host (for example GitHub) no longer stall fetching for every other host.
- Feeds whose entries carry no dates are no longer polled every 5 minutes; adaptive polling never drops below 5 minutes.
- A feed whose fetch crashed is no longer stuck until the next restart.

**Security**
- A proxy's own host name, which skips the private-address check so a sidecar proxy works, can no longer be used as a feed URL or redirect target through that proxy.
- Internal DTD subsets are refused wherever they appear in the document prolog; before, a declaration placed after 64 KiB of padding was not detected.

**Development**
- Property tests (proptest) for previously fixed bugs and core invariants: feed clean-up, adaptive scheduling bounds, private-address refusal, URL redaction and HTML sanitising. See `docs/testing.md`.
- `CONTRIBUTING.md`, `SECURITY.md`, issue and pull-request templates. CI checks pull-request titles (Conventional Commits), changelog entries and regression tests for fixes, and runs `pnpm audit`.
- Dependabot now updates the Docker base images, which were previously hidden in `ARG` defaults it does not read; all update cooldowns are 14 days.

### 中文

**性能**
- 内存占用大幅下降：释放的内存会立即归还系统，不再在密码哈希和批量抓取之后长期驻留。500 个订阅、约 2.8 万条目时，全部刷新后 60 秒的常驻内存从 139 MiB 降到 31 MiB，空实例空闲从 18 MiB 降到 10 MiB。可用 `MIMALLOC_PURGE_DELAY` / `MIMALLOC_ARENA_EAGER_COMMIT` 覆盖。
- 内容与上次抓取完全相同的订阅（服务器不提供 `ETag` / `Last-Modified` 时）按 `304 Not Modified` 处理：不解析、不清洗、不写数据库。
- 网页界面以预压缩形式提供（按 `Accept-Encoding` 选择 brotli 或 gzip）：首次加载约 76 KiB，原为 295 KiB，运行时不做压缩。

**变更**
- `master` 构建的版本号带提交号（`0.1.1+abc1234`），可在“设置 → 系统”中区分 `edge` 镜像与正式版本。

**修复**
- 无法订阅 GitHub 仓库的 **Tags**：GitHub 的 `tags.atom` 每个条目都带一个空的 `<content>`，解析器会以 “missing text” 拒绝整个文档。现在会忽略空的 Atom 文本元素（包括空 CDATA）；能正常解析的 feed 不做任何改动，清理过程为线性时间。
- 同一主机（例如 GitHub）的大量订阅不再拖慢其他主机的抓取。
- 条目没有日期的订阅不再每 5 分钟抓取一次；自适应间隔不会低于 5 分钟。
- 抓取过程崩溃的订阅不再卡住直到重启。

**安全**
- 代理自身的主机名会跳过私网地址检查（以便使用 sidecar 代理），现在不能再经该代理作为订阅地址或重定向目标被抓取。
- 文档序言中任意位置的内部 DTD 子集都会被拒绝；此前放在 64 KiB 填充之后的声明检测不到。

**开发**
- 为已修复的 bug 和核心不变量加入性质测试（proptest）：feed 清理、自适应调度边界、私网地址拒绝、URL 脱敏、HTML 清洗。见 `docs/testing.md`。
- 新增 `CONTRIBUTING.md`、`SECURITY.md`、Issue 与 PR 模板。CI 检查 PR 标题（Conventional Commits）、更新日志条目和修复的回归测试，并运行 `pnpm audit`。
- Dependabot 现在会更新 Docker 基础镜像（此前写在它不读取的 `ARG` 默认值里）；所有更新冷却期为 14 天。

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

[Unreleased]: https://github.com/DejavuMoe/NanoRSS/compare/v0.2.12...HEAD
[0.2.12]: https://github.com/DejavuMoe/NanoRSS/compare/v0.2.11...v0.2.12
[0.2.11]: https://github.com/DejavuMoe/NanoRSS/compare/v0.2.10...v0.2.11
[0.2.10]: https://github.com/DejavuMoe/NanoRSS/compare/v0.2.9...v0.2.10
[0.2.9]: https://github.com/DejavuMoe/NanoRSS/compare/v0.2.8...v0.2.9
[0.2.8]: https://github.com/DejavuMoe/NanoRSS/compare/v0.2.7...v0.2.8
[0.2.7]: https://github.com/DejavuMoe/NanoRSS/compare/v0.2.6...v0.2.7
[0.2.6]: https://github.com/DejavuMoe/NanoRSS/compare/v0.2.5...v0.2.6
[0.2.5]: https://github.com/DejavuMoe/NanoRSS/compare/v0.2.4...v0.2.5
[0.2.4]: https://github.com/DejavuMoe/NanoRSS/compare/v0.2.3...v0.2.4
[0.2.3]: https://github.com/DejavuMoe/NanoRSS/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/DejavuMoe/NanoRSS/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/DejavuMoe/NanoRSS/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/DejavuMoe/NanoRSS/compare/v0.1.9...v0.2.0
[0.1.9]: https://github.com/DejavuMoe/NanoRSS/compare/v0.1.8...v0.1.9
[0.1.8]: https://github.com/DejavuMoe/NanoRSS/compare/v0.1.7...v0.1.8
[0.1.7]: https://github.com/DejavuMoe/NanoRSS/compare/v0.1.6...v0.1.7
[0.1.6]: https://github.com/DejavuMoe/NanoRSS/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/DejavuMoe/NanoRSS/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/DejavuMoe/NanoRSS/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/DejavuMoe/NanoRSS/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/DejavuMoe/NanoRSS/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/DejavuMoe/NanoRSS/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/DejavuMoe/NanoRSS/releases/tag/v0.1.0
