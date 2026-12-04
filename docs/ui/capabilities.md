# 当前 UI 能力与状态（审计）

依据 `chore/pfui-v4-ui-audit` 分支（基于 `ea33887`）的生产代码整理，只记录现有行为，不含提议、计划或设计意见。
证据为文件路径（含行号）、接口名与测试名。路径相对仓库根目录；`web/src/` 下的文件简写为 `src/…` 时均指前端。

## 用户与主要任务

- 用户：自托管实例的唯一所有者（单用户）。首次启动用服务日志中的一次性 `setup_token` 创建账户，之后用户名 + 密码登录
  （`web/src/routes/Setup.svelte`、`web/src/routes/Login.svelte`；`docs/design.md` §1.1、§8）。
- 主要任务（按界面入口）：
  - 阅读：按「未读 / 全部 / 星标 / 某订阅 / 某文件夹」浏览文章列表，打开文章，标记已读 / 星标，全部标为已读，抓取全文，专注阅读
    （`web/src/routes/Reader.svelte`、`web/src/reader/*`）。
  - 订阅：添加 Feed 地址 / 网站首页（自动发现）/ GitHub 仓库子源，编辑、测试抓取、暂停 / 恢复、批量操作、退订与重新订阅
    （`web/src/dialogs/AddDialog.svelte`、`web/src/routes/settings/{Feeds,FeedEditor,BulkBar}.svelte`）。
  - 整理：文件夹新建 / 重命名 / 排序 / 删除（`settings/Folders.svelte`）。
  - 网络：命名代理的增删改与连接测试，全局默认代理与 User-Agent（`settings/Proxies.svelte`、`settings/General.svelte`）。
  - 分享：配置唯一的公开页面 `/p/{slug}` 及其 RSS / Atom / JSON Feed / OPML 输出（`settings/Public.svelte`、`src/public/mod.rs`）。
  - 迁移与维护：OPML 导入 / 导出、数据库备份、查看系统状态、修改密码、退出登录（`settings/{Opml,General,Account}.svelte`）。
- 访客（无账户）：只能访问服务端渲染、零 JS 的公开页面 `/p/{slug}` 与其订阅源（`src/web/public.rs`、`src/public/mod.rs`）。

## Surfaces

应用外壳：`web/src/App.svelte` 按 `phase()`（`web/src/lib/model/boot.ts:15`）在 `failed / setup / signed-out / loading / ready` 间切换。
登录与初始化不依赖路径：任何 SPA 路径在未登录时都显示登录卡片，登录后留在原路径（e2e：`signing out shows the sign-in page; signing in returns to the page one was on, without the unsaved settings`）。

| Surface ID | 路由 / 窗口 / 设备 | 用途 | 主要操作 | 证据 |
|---|---|---|---|---|
| `boot` | 任意 SPA 路径，`/auth/state` 未回或共享数据加载中 / 失败 | 启动 | 失败时「重试」（`location.reload()`） | `App.svelte:69-92`；`lib/model/boot.ts`；`boot.test.ts` |
| `setup` | 任意路径，`needs_setup: true` | 创建首个账户 | 填写设置令牌、用户名、密码，「创建账户」 | `routes/Setup.svelte`；e2e `setup creates the first account and opens an empty reader` |
| `login` | 任意路径，未登录 | 登录 | 用户名、密码（可显示），「登录」 | `routes/Login.svelte` |
| `reader` | `/unread`、`/all`、`/starred`、`/feed/:id`（默认全部，`?view=unread`）、`/folder/:id`（默认未读，`?view=all`）；`?entry=:id` 打开文章；其他非设置路径（含 `/`）替换为 `/unread` | 三栏阅读 | 见下列子面 | `routes/Reader.svelte:31-41,69-81` |
| `reader.sidebar` | 阅读器左栏（< 64em 为抽屉） | 导航 | 顶部：品牌链接 `/unread`，右侧主题循环按钮、「设置」（齿轮图标链接 `/settings`）、「添加订阅」；「搜索或跳转」（⌘/Ctrl K）、三个视图、文件夹树（折叠 / 展开）、订阅项（未读数、出错 / 暂停标记）；有异常时底部固定「{n} 个订阅异常」→ `/settings/feeds?status=problems` | `reader/Sidebar.svelte` |
| `reader.list` | 阅读器中栏 | 当前范围的文章列表 | 菜单按钮（< 64em）、标题与未读数、编辑订阅链接（订阅范围）、未读 / 全部分段（星标范围无）、刷新 /「立即抓取并刷新」/「恢复抓取」、全部标为已读（原地确认）、行内星标 / 已读快捷按钮（悬停）、按日分组、末尾自动加载下一页 | `reader/ListPane.svelte` |
| `reader.article` | 阅读器右栏（< 48em 时与列表轮换） | 阅读文章 | 「返回列表」（手机）、「退出专注」（专注时）、上一篇 / 下一篇、位置 `pos / total`、标为已读 / 未读、星标、全文、原文、专注阅读；正文、附件、上下篇卡片；手机底部五格操作栏 | `reader/Article.svelte` |
| `reader.drawer` | 宽度 < 64em，点菜单按钮 | 抽屉式导航 | 链接导航后自动关闭；点遮罩或 Esc 关闭 | `Reader.svelte:99-109,266-282`；`app.css:1002-1015` |
| `reader.zen` | 有打开的文章时按 `f` / 专注按钮 / 命令面板 | 只显示文章栏 | 「退出专注」、`f`、Esc | `Reader.svelte:167-172`；`app.css:733-738` |
| `settings` | `/settings`、`/settings/{feeds,folders,github,opml,public,proxies,general,account}`；未知分区替换为 `/settings` | 管理 | 左侧分区导航（宽屏）/ 两级堆栈（手机）；「返回阅读」、搜索按钮；分区行尾「未保存」 | `routes/Settings.svelte` |
| `settings.index` | `/settings`，宽度 < 48em | 分区索引 | 分组列表（内容 / 分享 / 系统）+ 箭头 | `Settings.svelte:33-37,75-99` |
| `settings.feeds` | `/settings/feeds`（宽屏下 `/settings` 也显示它）；`?status=problems`、`?folder=<id\|none>`、`?edit=<id>` | 订阅管理 | 「全部刷新」、「添加订阅」、按标题或网址筛选、文件夹筛选、全部 / 异常标签、按文件夹分组（可折叠、组复选框）、每行刷新 / 恢复、编辑、勾选 | `settings/Feeds.svelte` |
| `settings.feeds.editor` | 订阅行内展开（一次一个） | 编辑一个订阅 | 订阅地址、标题、文件夹、网络、抓取间隔、User-Agent、启用抓取、自动抓取全文、「测试抓取」、「退订」（原地确认）、取消、保存 | `settings/FeedEditor.svelte` |
| `settings.feeds.bulkbar` | 勾选任意行后，页底悬浮条 | 批量操作 | 移到文件夹、网络（菜单式下拉）、暂停抓取、恢复抓取、立即刷新、退订（对话框）、取消选择 | `settings/BulkBar.svelte` |
| `settings.feeds.receipt` | 退订后原行位置（批量退订在表顶） | 退订回执 | 「重新订阅」（非 GitHub）、关闭；8 s 后自动消失（悬停 / 聚焦时延后） | `Feeds.svelte:104-150,162-184` |
| `settings.folders` | `/settings/folders` | 文件夹 | 新建、上移 / 下移、管理其中订阅（→ `/settings/feeds?folder=`）、重命名（行内）、删除（原地确认） | `settings/Folders.svelte` |
| `settings.github` | `/settings/github` | GitHub Token 与已订阅仓库 | 「订阅仓库」（打开添加对话框）、添加 / 替换 Token「校验并保存」、删除（原地确认）、仓库子源 chip 链接到 `/feed/:id` | `settings/Github.svelte` |
| `settings.opml` | `/settings/opml` | OPML 导入 / 导出 | 选择文件或拖入（全页拦截拖放）、「下载 OPML」（`/api/v1/opml/export`） | `settings/Opml.svelte` |
| `settings.public` | `/settings/public` | 公开页面（第一个 Collection） | 打开公开页、公开开关、地址（`/p/` 前缀）、随机地址（原地确认）、五个地址行的复制 / 新标签打开、成员勾选、标题、简介、每篇文章显示、最多输出、四个开关、保存条 | `settings/Public.svelte` |
| `settings.proxies` | `/settings/proxies` | 代理 | 添加代理、编辑（表单在列表上方）、清除密码 / 撤销、测试连接、删除（原地确认） | `settings/Proxies.svelte` |
| `settings.general` | `/settings/general` | 通用设置与系统 | 主题、语言（立即生效，只存本机）、阅读 / 抓取 / 数据保留（保存条提交）、系统信息、立即备份 | `settings/General.svelte` |
| `settings.account` | `/settings/account` | 账户 | 修改密码、退出登录 | `settings/Account.svelte` |
| `dialog.add` | 全局模态，`shell.open('add')`（侧栏 +、空状态、订阅页、GitHub 页、命令面板） | 添加订阅 | 网址或 `owner/repo`；网络设置折叠；查找订阅源 → 候选单选 → 订阅；GitHub 子源（Releases / Commits / Tags） | `dialogs/AddDialog.svelte` |
| `dialog.palette` | 全局模态，⌘/Ctrl+K（再按关闭）、侧栏搜索按钮、设置导航搜索按钮 | 搜索或跳转 | 按标签过滤命令、文件夹、订阅；↑↓ Enter；指针选择 | `dialogs/Palette.svelte` |
| `dialog.help` | 全局模态，`?`、命令面板 | 快捷键表 | 关闭 | `dialogs/HelpDialog.svelte`；`lib/keyboard.ts:26-58` |
| `dialog.bulk-unsub` | 批量条「退订」 | 批量退订确认 | 名单、≥ 10 个时输入数量、取消、「退订 {n} 个订阅」 | `BulkBar.svelte:68-91,136-171` |
| `toasts` | 全局，顶层 popover 区域 `#toasts` | 没有落点的结果 / 失败 | 关闭（「关闭通知」）、可选动作（「查看」）；5 s 自动消失，悬停 / 聚焦暂停 | `ui/Toasts.svelte`；`lib/ui.svelte.ts:47-68` |
| `confirm` | 原地确认（`ui/Confirm.svelte` 与 FeedEditor 的整行确认） | 二次确认 | 取消 / 确认；Esc、点外部撤销；400 ms 防误触 | `ui/Confirm.svelte`；`lib/ui.svelte.ts:70-125` |
| `tooltip` | 全局 `.tip`（`data-tip` 控件、被截断的单行文本） | 名称与快捷键提示 | 悬停 450 ms 或键盘聚焦出现；Esc、滚动、按下时隐藏；触摸不出现 | `lib/ui.svelte.ts:160-320` |
| `public.page` | `GET /p/{slug}`、`?before={cursor}`（服务端渲染，零 JS） | 公开文章列表 | 标题、简介、订阅格式导航、按日分组的行、「更早的文章」 | `src/public/mod.rs:375-425`；`src/web/public.rs` |
| `public.entry` | `GET /p/{slug}/{sort_at}-{条目标识}`（`show_content` 为 summary / full） | 公开单篇 | 返回列表、原文、上一篇 / 下一篇 | `src/public/mod.rs:495-575` |
| `public.feeds` | `/p/{slug}/feed.xml`、`feed.atom`、`feed.json`、`subscriptions.opml` | 机器可读输出 | — | `src/public/mod.rs:578-743` |

## 领域对象与术语

| 对象 / 概念 | 用户可见字段 / 取值 | 允许的操作 | 权限 / 归属规则 | 证据 |
|---|---|---|---|---|
| 账户（用户） | 用户名（≤ 64）、密码（≥ 12，不可与用户名相同，常见弱密码拒绝） | 初始化、登录、改密码（撤销其他会话）、退出 | 单用户；会话 30 天绝对 / 7 天空闲；非 GET 需 `X-CSRF-Token` | `Setup.svelte:49-52`；`Account.svelte`；`docs/design.md` §8.1-8.2；`lib/api/client.ts:35` |
| 订阅（Feed，界面称「订阅」） | 标题（`user_title` 或源标题）、地址、图标或首字母、文件夹、网络（跟随默认 / 直连 / 代理 X）、抓取间隔（分钟，0 = 自适应）、User-Agent、启用、自动抓取全文、状态（正常 / 等待抓取 / 出错 n 次 / 已暂停 / 已停用）、上次成功 / 上次尝试 / 下次时间、GitHub 与「非公开」标签 | 添加、编辑、测试抓取、立即抓取、恢复、批量移动 / 网络 / 暂停 / 恢复 / 刷新 / 退订、重新订阅 | GitHub 子源地址只读、无全文开关；退订删除其文章与阅读记录 | `lib/api/types.ts:22-51`；`reader/status.ts`；`lib/model/feeds.ts`；`FeedEditor.svelte` |
| 订阅状态 | `feedStatus()`：已暂停：连续失败 {n} 次后自动暂停 / 已暂停：{reason} / 已停用 / 出错 {n} 次：{error} / 等待首次抓取 / 正常，{time}更新；`feedState()` 表格用词：已停用 / 已暂停 / 出错 {n} 次 / 等待抓取 / 正常 | — | 「异常」= 停用或 `error_count > 0` | `reader/status.ts:21-46`；`lib/model/feeds.ts:8-30`；`feeds.test.ts` `health: …` |
| 文件夹（`trc('field','文件夹')`） | 名称（≤ 100）、顺序、订阅数、未读数 | 新建、重命名、排序（整体一次保存）、删除（订阅变为未分类） | 一级；同名冲突 `duplicate` | `Folders.svelte`；`docs/design.md` §9 `PUT /folders/order` |
| 未分类 | 无文件夹的订阅（筛选值 `none`、公开页「未分类」复选框只勾当前订阅） | — | 不是文件夹 | `Feeds.svelte:40-44`；`Public.svelte:116-122` |
| 文章（Entry） | 来源、标题（空 →「（无标题）」）、摘要、时间（2 天内显示时刻，之后相对）、作者、域名、未读点、星标、附件（类型、主机、大小）、正文 / 全文 | 打开（可自动标已读）、标已读 / 未读、星标、抓取全文 / 切回 Feed 原文、打开原文、全部标为已读（截至 `newest_cursor`） | 只渲染服务端清洗过的 `content_html` / `full_html` | `types.ts:79-101`；`ListPane.svelte:197-232`；`Article.svelte:186-238`；`lib/model/entries.ts` |
| 视图 / 范围（Scope） | 未读、全部、星标；订阅、文件夹；`?view=` 覆盖默认 | 切换；星标视图无未读 / 全部分段与全部已读 | 订阅默认全部，文件夹与三个视图默认未读 | `Reader.svelte:30-40` |
| 代理 | 名称、协议（socks5h / socks5 / http / https）、主机、端口、用户名、是否已设密码、使用它的订阅数、默认标记 | 添加、编辑、清除密码、测试连接、删除 | 被使用或为默认时删除 → 409 `in_use`；密码只写不读；不可用时不回退直连 | `Proxies.svelte`；`lib/model/proxies.ts` |
| GitHub Token | `****last4`、账号、API 额度「{remaining} / {limit}，{time}重置」、有效 / 无效标签 | 添加 / 替换（校验）、删除 | 单个全局；加密存储 | `Github.svelte` |
| GitHub 仓库子源 | `owner/repo`、Releases / Commits / Tags（+ 分支） | 订阅（多选子源） | 非公开仓库标记「仓库已不再公开，已从公开页面移除」 | `AddDialog.svelte:21-26,139-161`；`Github.svelte:130-148` |
| 公开页面（Collection） | 公开开关、地址 slug（3–64 小写字母、数字、连字符）、网页 / RSS / Atom / JSON Feed / OPML 地址、成员（文件夹、订阅）、标题（≤ 200）、简介（≤ 1000）、每篇文章显示（仅标题 / 摘要 / 全文）、最多输出（1–500 篇）、提供订阅源、隐藏来源网站与订阅地址、禁止搜索引擎索引、公开 OPML | 保存、放弃、更换随机地址、复制、打开 | 界面只管理第一个集合；非公开仓库不能加入；停用订阅「已停用，不会输出」；不公开阅读状态、星标、错误、代理 | `Public.svelte`；`lib/model/public.ts`；`docs/design.md` §7 |
| 设置（Settings） | 打开文章时标为已读、键盘快捷键、每页文章数（10–100）、默认抓取间隔（5–1440 分钟）、默认代理、User-Agent（占位为 `default_user_agent`）、获取网站图标、已读 / 未读文章保留天数（1–3650） | 保存条提交 / 放弃 | 未保存表单在应用打开期间保留（`drafts`），导航标「未保存」，关闭页面前 `beforeunload` | `General.svelte`；`lib/model/settings.ts`；`lib/model/drafts.ts`；`App.svelte:53-60` |
| 系统状态 | 版本（链接到 GitHub release）、启动于、数据库大小、正在抓取 {n} 个订阅、警告 `kek_in_data_dir` / `no_https` | 立即备份 → `backups/` | — | `General.svelte:57-60,177-205` |
| 本机偏好 | 主题（浅色 / 深色 / 跟随系统，`localStorage nanorss.theme`）、语言（跟随浏览器 / 简体中文 / English，`nanorss.lang`） | 切换 | 只影响这个浏览器 | `lib/theme.svelte.ts`；`lib/i18n.svelte.ts` |

## 状态矩阵

字符串为界面原文（zh-CN msgid；英文见 `web/public/i18n/en.json`）。「—」表示该面没有此状态。

| 面 / 流程 | 就绪 | 加载中 | 空 | 错误 | 禁用 | 权限 / 离线 | 进度 / 取消 / 重试 | 平台相关 |
|---|---|---|---|---|---|---|---|---|
| `boot` | 进入 setup / login / reader | 页面空白，仅读屏文本「加载中…」（`App.svelte:91`） | — | 卡片：标志 + NanoRSS + 危险 Notice（`errorText`）+「重试」（`App.svelte:69-79`）；`/auth/state` 或任一共享数据（folders / feeds / counters / settings / proxies）失败 | — | 网络失败文案「网络连接失败，请检查网络后重试。」（`errors.ts:14`）；共享数据加载中若遇 401 → 登录页而非错误（`boot.test.ts` `a session that ended while its data was loading shows sign-in, not the error`） | 「重试」整页刷新 | — |
| `setup` | 表单 + 说明「一次性设置令牌已打印在服务启动日志中（`setup_token`）。」 | 按钮 `aria-busy`（`Setup.svelte:55`） | — | 字段错误（「请填写{label}」「至少需要 {n} 个字符」「不能与用户名相同」）；提交错误 Notice：「设置令牌不正确」「密码太常见或太简单」、`invalid_username` 原文 | — | 网络错误 Notice | 再次提交 | — |
| `login` | 表单 | 按钮 `aria-busy` + `aria-disabled` | — | Notice `#login-err`：「用户名或密码不正确」；429：「尝试次数过多，请 {n} 秒后再试」，按钮 `aria-disabled` 至 `Retry-After` 结束，期间提交只播报（`Login.svelte:17-37`） | 限速期间 | 网络错误 Notice | 等待后重试 | — |
| 会话过期（任一非 `/auth/` 请求 401） | — | — | — | — | — | 立即切到登录页，关闭对话框、撤销原地确认、清空未保存表单（`api/client.ts:54`；`session.svelte.ts:12`；`App.svelte:33-41`） | 登录后回到原路径 | — |
| `reader.list` | 按日分组列表（「今天」「昨天」/ 日期）；行：未读点、来源、星标、时间、标题、摘要 | 7 行骨架 + 读屏「加载中…」（`ListPane.svelte:167-173`）；同范围刷新保留现有行（`reloading`），刷新按钮转圈 | 无订阅：「还没有订阅」+「添加 Feed 地址、网站首页或 GitHub 仓库，也可以从其他阅读器导入 OPML。」+「添加订阅」「导入 OPML」；未读为空：「没有未读文章」+「新文章抓取后会出现在这里。」+「查看全部文章」；其他：「没有文章」（`ListPane.svelte:174-195`） | `Failure`：「无法加载文章列表」+ 原因 +「重试」（只重载列表，不先抓取）；下一页失败：「无法加载更早的文章」+「重试」（`role=alert`） | 全部已读按钮在未读数为 0 时 `disabled`；星标视图无分段与全部已读 | 行内星标 / 已读失败 → 乐观回滚 + toast（`entries.ts:169-194`） | 下一页：末尾停留 600 ms 自动加载，或「加载更多」；进行中「正在加载更早的文章…」；到底「没有更早的文章」 | `hover: none` 时隐藏行内快捷按钮（`app.css:621`）；< 48em 隐藏未读数 |
| 全部标为已读 | 图标按钮 | 确认按钮 `aria-busy`（`running`） | — | toast（`Reader.svelte:152-158`） | 计数为 0 | — | 原地确认：「取消」+「将 {n} 篇标为已读」；Shift+A 第一次布防、第二次执行；完成后播报「已将 {n} 篇标为已读」 | — |
| 订阅范围刷新 | 第二行显示状态（`ui/Status.svelte`） | 刷新按钮 `aria-busy` | — | 抓取失败：状态行变为「出错 {n} 次：…」；其他错误 toast（如 `too_soon`「刚刚已执行过，请稍后再试」） | — | — | 结果原地闪现 4 s：「已更新，新增 {n} 篇」「没有新文章」「已恢复抓取」（`status.ts:86-113`）；`busy` 时等待调度器结果 | 停用订阅显示「恢复抓取」（play） |
| `reader.article` | 头部（来源链接、标题链接原文、作者 · 时间 · 域名 · 已抓取全文）、正文、附件、上下篇卡片 | 已知列表信息先显示，正文 8 行骨架 + 读屏「正在加载文章…」；直接用地址打开且不在列表中：只有骨架 | 未选文章：标志 +「选择一篇文章开始阅读」+（快捷键开启时）j / ⌘K / ? 提示；文章无正文：「（没有正文）」 | 「无法加载这篇文章」+（有摘要时）「{error}。下面显示的是列表里的摘要。」+「重试」；全文失败：「无法抓取全文」+「{error}。下面显示的仍是 Feed 提供的内容。」+「重试」 | 首 / 末篇时上 / 下一篇禁用，卡片写「没有了」；无原文 URL 时不显示「全文」「原文」 | — | 全文按钮转圈 + `aria-busy`；`d` 播报「已抓取全文」「已显示 Feed 原文」「无法抓取全文」 | 文章栏宽 < 38rem 时操作只显示图标（`app.css:996-999`）；< 48em 见下 |
| `reader.zen` | 只剩文章栏，「退出专注」 | — | 无文章时不可进入 | — | — | — | Esc / f 退出；播报「已进入专注阅读」「已退出专注阅读」 | < 48em 隐藏「返回列表」 |
| `reader.sidebar` | 视图计数（> 999 显示 `999+`）、文件夹树、订阅行出错 / 暂停图标（读屏「（出错）」「（已暂停）」） | 随 `boot` | 无订阅时不显示「订阅」分组 | — | — | — | — | < 64em 为模态抽屉（`role=dialog`、`aria-modal`、其他栏 `inert`） |
| `dialog.add` | 输入步：网址框 + 「网络设置」折叠 | 主按钮 `aria-busy` + `aria-disabled` | 发现结果为空 → 服务端 `no_feed_found`「这个地址没有找到订阅源」 | 错误一律写在网址字段下：「网址无效」「无法订阅这个地址（{error}）」「已经订阅过这个地址」「请输入 owner/repo 或 GitHub 仓库地址」「不支持非公开仓库」；其他码显示服务端英文原文 | 输入非空或在候选步时不允许点外部关闭（`closedby=closerequest`） | 网络错误写在字段下 | 候选步「返回」回到输入步；成功后关闭并 toast「已订阅 {name}」/「已订阅 {repo} 的 {kinds}」+「查看」 | < 48em 为底部弹层 |
| `dialog.palette` | 分组：操作 / 转到 / 文件夹 / 订阅 | — | 「没有匹配的订阅或命令」 | — | 阅读器外无「全部标为已读」「刷新列表」「专注阅读」 | — | — | < 48em 贴顶、隐藏底部按键说明 |
| `settings.feeds` | 页头描述「{n} 个订阅，{unread} 篇未读」；分组表 | 无独立加载（共享数据） | 「没有匹配的订阅」（含没有任何订阅时）；异常标签无结果：「没有出错或已停用的订阅」 | 行刷新失败 toast；全部刷新失败 toast | — | — | 全部刷新：描述行临时变为「已将全部订阅加入抓取队列」并轮询 `/system/status`；行结果闪现在名称下一行 | < 48em 行变两行，隐藏副行（`app.css:1285-1297`） |
| `settings.feeds.editor` | 状态行「上次成功 {success}·下次 {time}」或 Notice（出错 danger / 停用 warn，含 403 / DNS 提示） | 保存按钮 `aria-busy` | — | 地址重复 / 无效 → 字段错误「已经订阅了这个地址」/「网址无效」；其他 toast；退订失败 Notice「退订失败」「订阅没有变化，可以再试一次。」 | GitHub 子源地址 `readonly` | — | 测试抓取：「测试中…」→「可以正常抓取（HTTP {status}，{ms} ms）」/「有响应（HTTP {status}），但内容不是有效的订阅源」/ 网络错误原文 /「站点返回 HTTP {status}（{ms} ms）」；结果区预留两行；退订原地确认「退订后，它的文章和阅读记录会一并删除。」「保留订阅」「确认退订」 | — |
| `settings.feeds.bulkbar` | 「已选 {n} 个订阅」 | 「立即刷新」`aria-busy`；对话框确认 `aria-busy` | — | toast | 无可暂停 / 可恢复时对应按钮 `aria-disabled` | — | 结果写在条内 3.2 s：「已将 {n} 个订阅移动到「{name}」」「已更新 {n} 个订阅的网络设置」「已恢复 {n} 个订阅，正在抓取」「已暂停 {n} 个订阅」「已将 {n} 个订阅加入抓取队列」；对话框 ≥ 10 个时「输入 {n} 确认」，不符「请输入 {n}」 | 容器 < 42rem 两行，< 30rem 去分隔线 |
| `settings.folders` | 表格 + 说明 | 新建按钮 `aria-busy` | 「还没有文件夹」「新建文件夹后，可以在订阅页把订阅移进去。」 | 新建失败写在字段下（如「已有同名文件夹」）；重命名 / 删除 / 排序失败 toast，排序回退到服务端最后确认的顺序 | 首行上移、末行下移禁用 | — | 重命名空名：输入框标红并播报「请填写名称」，不取消（e2e `folders are reordered with one request, and an empty name does not cancel a rename`） | — |
| `settings.github` | Token 行 + 已订阅仓库 | 读取中：无状态行，表单标签为「添加 Token」 | 「未配置。没有 Token 时仅使用 Atom（最近约 10 条）。」；「还没有订阅 GitHub 仓库。」 | `Failure`「无法读取 Token 状态」+「重试」（此时不显示表单）；保存失败写在字段下（「GitHub 拒绝了这个 Token」等） | — | — | 删除原地确认「确认删除」+「之后每个仓库只能取到最近约 10 条」 | — |
| `settings.opml` | 拖放区「选择 OPML 文件，或把文件拖到这里」「UTF-8，最大 2 MiB」 | 「正在导入…」+ 转圈 | — | danger Notice：「只能导入 .opml 或 .xml 文件」「文件超过 2 MiB」或服务端错误 | 导入中不接受新文件 | — | 完成：ok Notice「新增 {imported} 个，已存在 {existing} 个，失败 {failed} 个。」+ 失败地址列表；拖入时「松开以导入」 | — |
| `settings.public` | 四组 + 页注 + 保存条「所有修改已保存」 | 两组骨架 + 读屏「加载中…」 | 未发布：地址为空、地址行「未公开」、「打开公开页」禁用、无「随机地址」 | `Failure`「无法加载公开页面的设置」+「重试」；地址错误写在 slug 字段（「这个地址已被占用」等）；其他 toast；复制失败 toast「无法复制，请手动选中地址复制」 | 未公开 / 未输出的地址行变淡且按钮禁用；随文件夹的订阅与非公开仓库复选框禁用 | — | 保存条「有未保存的修改」「放弃修改」「保存」；随机地址原地确认「更换地址」「旧链接会立即失效」→ 播报「已更换地址，旧链接已失效」；复制后图标变勾 1.6 s | < 48em 地址行两行 |
| `settings.proxies` | 表格 + 页注 | 保存按钮 `aria-busy`；进入时静默重读 `/proxies` | 无代理时只有空表格框，无文案 | 保存失败 toast；删除被拒 Notice「无法删除：代理正在使用」+ 使用数（是否默认两种文案） | 清除密码后密码框 `disabled` | — | 测试连接：「测试中…」→「连接正常（HTTP {status}，{ms} ms）」/ 错误原文 | — |
| `settings.general` | 界面 / 阅读 / 抓取 / 数据保留 / 系统 | 系统分组在状态读取完成前不出现 | — | `Failure`「无法读取系统状态」（备份行仍在）；保存失败 toast；警告 Notice（KEK 同目录、未检测到 HTTPS） | 保存条在无改动时按钮 `disabled` | — | 备份按钮 `aria-busy`，完成后说明行「已备份到 {path}（{size}）」；切换语言播报「界面语言已切换」 | — |
| `settings.account` | 修改密码表单 + 会话 | 按钮 `aria-busy` | — | 「当前密码不正确」写在当前密码字段；弱密码写在新密码字段；其他 toast；退出失败 toast | — | 退出时 401 视为已退出（`session.svelte.ts:38-45`） | 成功 ok Notice「密码已修改，其他会话已退出」 | — |
| `toasts` | 文本 + 可选动作 + 关闭 | — | 无 toast 时区域隐藏 | 失败文案为 `errorText` | — | — | 5 s 后淡出；悬停 / 聚焦时暂停；以 popover 显示在模态之上 | < 48em 底部上移 |
| `public.page` | 标题、简介、格式导航、按日分组（UTC）、每页 30 条 | — | 「还没有文章。新文章抓取后会出现在这里。」/ "No articles yet. …" | 404 纯文本 `not found`（停用、未知 slug、未知路径或查询参数）；429 纯文本 `too many requests` + `Retry-After` | `publish_feeds` 与 `publish_opml` 皆关：无格式导航 | 不读 cookie | 「更早的文章」翻页 | `prefers-color-scheme: dark`；断点 56em、37.5em（`src/public/style.css:240-255`） |

### 窄屏与触屏的布局行为

断点来自 `web/src/styles/app.css:991-1092`（`em` 以 16 px 计）：

| 宽度 | 阅读器 | 设置 |
|---|---|---|
| ≥ 75em（1200 px） | 三栏 `15.5rem / 23.5rem / 1fr` | 侧导航 + 页面 |
| 64–75em | 三栏 `14rem / 21rem / 1fr` | 侧导航 `14rem` |
| 48–64em（768–1023 px） | 两栏 `21rem / 1fr`；侧栏为左侧抽屉（`min(18rem, 86%)`，遮罩，其他栏 `inert`），列表栏出现菜单按钮 | 同上 |
| < 48em（< 768 px） | 单栏：无文章时只显示列表；`?entry=` 时只显示文章（`.has-entry`），工具栏仅留「返回列表」、全文（仅图标）、专注；上下篇卡片隐藏；底部五格操作栏（上一篇、标为已读 / 未读、星标、原文或空位、下一篇）；未读数隐藏 | 两级堆栈：`/settings` 为索引（顶部「‹ 返回阅读」与分区页的返回链接同位置、同样式），分区页顶部粘性「‹ 设置」；层级切换有方向性视图过渡；对话框为底部弹层 |

- 打开文章在手机上首次压栈、上下篇替换历史（`Reader.svelte:128-130`），浏览器返回即回到列表。
- 触屏（`pointer: coarse`）：所有控件目标 44 px（`tokens.css:174-176`），输入框字号 ≥ 16 px，侧栏搜索按钮不显示按键（`app.css:1097-1100`）。
- `hover: none`：列表行的星标 / 已读快捷按钮不显示（`app.css:621`）。
- 工具提示不响应触摸指针（`ui.svelte.ts:250`）。

## 系统接口

全部经 `web/src/lib/api/client.ts`：前缀 `/api/v1`，非 GET 带 `X-CSRF-Token`，网络失败为 `ApiError(0,'network')`，错误体 `{error:{code,message}}`，`Retry-After` 读入 `retryAfter`，非 `/auth/` 的 401 触发登出。路由表 `src/web/mod.rs:125-175`。

| UI 动作 | 接口 | 载荷 / 结果 | 失败行为 | 来源 / 测试 |
|---|---|---|---|---|
| 启动读会话 | `GET /auth/state` | `AuthState` | `boot` 失败卡片 | `session.svelte.ts:21`；`App.svelte:28-30` |
| 初始化 | `POST /auth/setup` | `{setup_token, username, password}` → `AuthState` | Notice（`invalid_setup_token`、`weak_password`、`invalid_username`） | `Setup.svelte` |
| 登录 | `POST /auth/login` | → `AuthState` | Notice；429 `too_many_attempts` 限速等待 | `Login.svelte` |
| 退出 | `POST /auth/logout` | 204 | 401 视为成功，其他 toast | `Account.svelte:70`；`session.svelte.ts:38` |
| 修改密码 | `POST /auth/password` | `{current, new}` | `wrong_password` / `weak_password` 字段错误，其余 toast | `Account.svelte` |
| 共享数据 | `GET /folders`、`/feeds`、`/counters`、`/settings`、`/proxies` | 并行 | 失败 → `boot` 失败卡片 | `stores/data.svelte.ts:27-29` |
| 跟随后台抓取 | `GET /system/status` + `GET /feeds`（每 2.5 s，最长 3 min），结束后 `GET /counters` | — | 静默停止 | `data.svelte.ts:42-67` |
| 文章列表 / 下一页 | `GET /entries?view&feed_id&folder_id[&cursor]` | `EntryPage` | 列表 `Failure` / 列表末尾错误 | `model/entries.ts:70-106`；`entries.test.ts` `load: …`、`more: …` |
| 打开文章 | `GET /entries/{id}`，随后（设置开启时）`PATCH /entries/{id}` `{read:true}` | `EntryDetail` | 文章 `Failure`；标已读失败静默保持未读 | `entries.ts:118-135`；`entries.test.ts` `open: …` |
| 标已读 / 星标 | `PATCH /entries/{id}` `{read}` / `{starred}` | 204 | 回滚 + 重读计数 + toast | `entries.ts:169-200`；`entries.test.ts` `read: …`、`star: …` |
| 全部标为已读 | `POST /entries/mark-read` `{scope, before: newest_cursor}` | `{marked}` | toast | `entries.ts:203-211`；`entries.test.ts` `mark all read: …` |
| 抓取全文 | `POST /entries/{id}/fulltext` | `EntryDetail`（`full_html`） | `no_fulltext` 等 → 文章内 `Failure` | `entries.ts:144-163`；`entries.test.ts` `full text: …` |
| 刷新阅读列表 | `GET /entries`（保留）+ `/counters` + `/feeds` | — | toast | `Reader.svelte:174-188` |
| 抓取单个订阅 | `POST /feeds/{id}/refresh` → `RefreshResult`；`busy` 时轮询 `GET /feeds/{id}`（1.5 s × 20） | — | `too_soon` 等 toast；`failed` 由状态行体现 | `reader/status.ts:66-113` |
| 恢复订阅 | `PATCH /feeds/{id}` `{enabled:true}` + 轮询 `GET /feeds/{id}` | — | toast | `status.ts:89-96` |
| 发现订阅源 | `POST /feeds/discover` `{url, proxy_mode, proxy_id}` | `{candidates}` | 字段错误 | `AddDialog.svelte:79` |
| 订阅 | `POST /feeds` `{url, folder_id, proxy_mode, proxy_id}` | `Feed` | 字段错误；`fetch_failed` / `duplicate` | `AddDialog.svelte:85`；e2e `a feed is added by its address and its articles are listed` |
| 订阅 GitHub 仓库 | `POST /github/repos` `{repo, sources:[{kind}], …}` | `Feed[]`（201） | 字段错误（`invalid_repo`、`private_repo`、`invalid_sources`、`duplicate`） | `AddDialog.svelte:72-77`；`src/web/github.rs:53-80` |
| 编辑订阅 | `PATCH /feeds/{id}`（`feedPatch`） | `Feed` | `duplicate` / `invalid_url` 字段错误，其他 toast | `FeedEditor.svelte:78-98`；`feeds.test.ts` `saving sends seconds …` |
| 测试抓取 | `POST /feeds/{id}/test`（`testBody`） | `FeedTest` | toast，结果区清空 | `FeedEditor.svelte:56-68`；`feeds.test.ts` `a test fetch tries the form as it is, not the stored feed` |
| 退订 | `DELETE /feeds/{id}` | 204 | Notice「退订失败」 | `FeedEditor.svelte:101-119` |
| 重新订阅 | `POST /feeds` + 可选 `PATCH /feeds/{id}`（`resubscription`） | — | 每个失败一条 toast「无法重新订阅 {name}：{error}」 | `Feeds.svelte:131-150`；`feeds.test.ts` `subscribe again: …` |
| 全部刷新 | `POST /feeds/refresh` | 204 | toast（60 s 内 `too_soon`） | `Feeds.svelte:94-102` |
| 批量修改 | `PATCH /feeds/bulk` `{ids, folder_id \| proxy_mode/proxy_id \| enabled}` | `Feed[]` | toast | `BulkBar.svelte:39-55` |
| 批量刷新 | `POST /feeds/bulk/refresh` `{ids}` | 202 | toast | `BulkBar.svelte:57-66` |
| 批量退订 | `POST /feeds/bulk/delete` `{ids}` | `{deleted}` | toast，对话框保持 | `BulkBar.svelte:74-91` |
| 订阅图标 | `GET /feeds/{id}/icon?v={icon}` | 图片 | `onerror` → 首字母 | `ui/FeedIcon.svelte` |
| 文件夹 | `POST /folders`、`PATCH /folders/{id}`、`DELETE /folders/{id}`、`PUT /folders/order` `{ids}` | — | 字段错误 / toast / 回退顺序 | `Folders.svelte`；`async.test.ts` `optimistic: …` |
| GitHub Token | `GET` / `PUT` / `DELETE /github/token` | `GithubToken` | 读取 `Failure`；保存字段错误；删除 toast | `Github.svelte` |
| 公开页面 | `GET /collections`、`POST /collections`、`PATCH /collections/{id}`（含 `rotate_slug: true`） | `Collection` | 读取 `Failure`；message 含 `slug` 时写在地址字段，其他 toast | `Public.svelte` |
| 代理 | `GET` / `POST /proxies`、`PATCH` / `DELETE /proxies/{id}`、`POST /proxies/{id}/test` | `Proxy`、`ProxyTest` | 保存 toast；`in_use` Notice；测试失败写入行内 | `Proxies.svelte`；e2e `the password of a proxy is removed only when that is asked for; an empty box keeps it` |
| 设置 | `PATCH /settings`（`settingsPatch`） | `Settings` | toast | `General.svelte:64-78`；e2e `an unsaved setting floats the save bar; …` |
| 系统 | `GET /system/status`、`POST /system/backup` | `SystemStatus`、`Backup` | `Failure` / toast | `General.svelte` |
| OPML | `POST /opml/import`（`text/x-opml` 原文）；`GET /opml/export`（`<a download>`） | `ImportStats` | danger Notice | `Opml.svelte` |
| 英文词表 | `GET /i18n/en.json` | 词表 | 失败保留中文 msgid | `i18n.svelte.ts:45-57` |
| 公开页 | `GET /p/{slug}`、`/p/{slug}/{file}` | HTML / XML / JSON | 404 / 429 纯文本 | `src/web/public.rs:87-130,261-267`；`src/public/tests.rs` |

`errorText()` 已本地化的错误码（`web/src/lib/errors.ts:13-55`）：`network`、`too_many_attempts`、`invalid_credentials`、`wrong_password`、`invalid_setup_token`、`weak_password`（两种）、`fetch_failed`、`no_feed_found`、`invalid_url`、`invalid_repo`、`private_repo`、`duplicate`（文件夹 / 代理 / 订阅）、`slug_taken`、`invalid_token`、`too_soon`、`busy`、`no_fulltext`（HTTP 状态 / 无正文）。其余服务端码（如 `invalid_sources`、`github_unreachable`、`invalid_opml`、`invalid_user_agent`、`invalid_slug`、`invalid_title`、`invalid_name`、`invalid_proxy`、`private_feed`、`unauthenticated`、`bad_origin`、`bad_csrf_token`）显示服务端英文 `message` 原文。

## 交互与无障碍

- 键盘（阅读器，`web/src/lib/keyboard.ts`；输入框 / `contenteditable` / `select` 中、有打开的 `<dialog>` 时、带 Ctrl / ⌘ / Alt 时、IME 组字时不触发；「通用 → 键盘快捷键」关闭后除 Esc 外全部停用）：
  - `j` / `k`：下一篇 / 上一篇并打开（列表末尾时 `j` 加载下一页）；`n` / `p`：移动高亮不打开；`o` / `Enter`：打开高亮项（焦点在链接或按钮上时 Enter 保持原义）。
  - `f` 专注阅读；`d` 抓取全文 / 显示 Feed 原文；`v` 新标签打开原文；`m` 切换已读；`s` 切换星标；`Shift+A` 全部标为已读（第一次布防，第二次确认）；`r` 刷新列表。
  - `g u` / `g a` / `g s`（1.5 s 内）转到未读 / 全部 / 星标；`?` 快捷键帮助；`Esc` 依次关闭抽屉 → 退出专注 → 关闭文章（即使快捷键关闭）。
  - `Ctrl/⌘+K` 打开 / 关闭命令面板（任何时候，输入框内也有效；其他对话框打开时不响应）（`Palette.svelte:176-184`）。
  - 文章工具栏为单一 Tab 停靠点，←/→/Home/End 移动（RTL 反向）（`Article.svelte:66-93`）。
  - 下拉框按 WAI-ARIA select-only combobox：↑↓ Enter 空格 Home End PageUp PageDown、首字母跳转、Esc、Tab 选中（`ui/Dropdown.svelte:78-110`）。
  - 命令面板：↑↓ 循环，Enter 执行，焦点留在输入框（`aria-activedescendant`）。
  - 文件夹重命名框 Esc 取消（`Folders.svelte:131-136`）。
- 焦点：
  - 抽屉打开时聚焦当前导航项，关闭时回到菜单按钮（`Reader.svelte:99-109`）；关闭文章时聚焦该行链接（`Reader.svelte:146-151`）；切换专注后聚焦专注按钮。
  - 模态用原生 `showModal()`，关闭后焦点回到打开者（`ui/Modal.svelte:33-47`）；添加对话框聚焦网址框，批量退订聚焦「取消」，命令面板聚焦输入框。
  - 原地确认聚焦「取消」，Esc 回到触发按钮（`ui.svelte.ts:99-125`）。
  - 表单校验失败聚焦第一个无效字段；服务端字段错误聚焦该字段（`validate.svelte.ts:79-98`）；按下期间不显示字段错误，松开后再显示（`model/press.ts`；`press.test.ts`；e2e `one press on Save reports a missing address on its field`）。
  - 保存 / 放弃后聚焦保存条文本（`role=status`）；订阅编辑保存后聚焦该行「编辑」；退订后聚焦回执按钮；重新订阅后聚焦新行「编辑」；删除文件夹后聚焦下一行删除按钮或新建框。
  - 手机设置层级切换：进入分区聚焦 `h1`，返回索引聚焦来源行（`Settings.svelte:53-71`）；页头 `h1` 为 `tabindex=-1`。
- 指针 / 触摸 / 拖放：
  - 同源 `<a>` 由路由拦截（修饰键、`target`、`download`、`/api/`、`/p/`、`/healthz`、`/i18n/` 除外）（`router.svelte.ts:61-69`）。
  - OPML 页面整页拦截文件拖放，只有落在拖放区才导入（`Opml.svelte:43-63`）。
  - 模态在无 `closedby` 支持时用按下 + 松开都在外部判断点外关闭（`Modal.svelte:49-74`）。
  - 原地确认：确认按钮在布防后 400 ms 内无效，按住 Enter 的重复事件无效。
  - 无右键菜单、无拖动排序（文件夹用上移 / 下移按钮）。
- 播报、标签与 live region：
  - 唯一礼貌 live region `#announcer`（`web/index.html:78`，`aria-label` 为「通知」），支持时改用 `document.ariaNotify`（`ui.svelte.ts:20-30`）。toast、就地闪现、校验错误、已读 / 星标切换、专注、全文、退订、删除等都会播报。
  - toast 区域 `role=region`「通知」；`Failure` 与多数错误 Notice 为 `role=alert`；加载文本为读屏专用 `role=status`。
  - 忙碌状态只用 `aria-busy`（样式据此画转圈）；图标按钮名称即提示文字，快捷键写入 `aria-keyshortcuts`。
  - 列表行读屏附加「未读：」「已加星标」，未读数附加「，」「 篇未读」；侧栏异常附加「（出错）」「（已暂停）」。
  - 被截断的单行文本悬停时以提示显示全文（`ui.svelte.ts:229-243`）。
- 动效（`tokens.css:121-125`：`--ease cubic-bezier(0.2,0,0,1)`、`--t-fast 120ms`、`--t-med 200ms`、`--t-slow 320ms`；规则见 `app.css:1102-1205`）：
  - 颜色状态无过渡；按下、开关滑块、分段药丸、箭头旋转、文件夹展开有过渡；菜单、提示、确认、对话框、toast、保存条、批量条淡入淡出；抽屉滑入；手机对话框自底部升起。
  - 手机设置层级用 View Transitions（`types: forward / backward`），仅在 `ViewTransition.prototype.types` 存在、页面可见且层级不同时（`router.svelte.ts:39-59`；`app.css:1178-1191`）。
  - `prefers-reduced-motion: reduce`：去掉位移与缩放，只保留 100 ms 淡入淡出；转圈 2.4 s、骨架 2.8 s；抽屉改为淡入（`app.css:1197-1206`）。
- 主题：`<html data-theme>` 为 `light` / `dark`，跟随系统时删除该属性；`main.ts` 在挂载前应用（CSP 不允许内联脚本）；侧栏按钮循环 跟随系统 → 浅色 → 深色（`lib/theme.svelte.ts`）。另有 `prefers-contrast: more`、`forced-colors: active` 适配（`app.css:79,211,1207`；`tokens.css:178`）。
- 语言：源字符串为简体中文 msgid（`tr()` / `trc(context, msgid)`），英文表 `web/public/i18n/en.json` 按需加载后一次切换，缺词回退为中文；「跟随浏览器」时非中文非英文浏览器得到英文（`i18n.svelte.ts:25-33`）；`<html lang>` 同步。产品署名「Powered by NanoRSS」固定不翻译（`ui/Credit.svelte`）。

## 平台、视口与运行时约束

- 浏览器 SPA，无原生壳、无 PWA / 离线（`docs/design.md` §1.2）。依赖 `<dialog>.showModal`（无则退回 `open` 属性）、Popover API（无则 `.dd-menu` / `.tip` / toast 为普通固定框，`app.css:1157-1159`）、`closedby`、View Transitions types、`ariaNotify`，均有降级分支。
- 视口：`width=device-width, initial-scale=1, viewport-fit=cover`，使用 safe-area inset；断点 48em / 64em / 75em，文章栏容器查询 38rem，批量条容器查询 42rem / 30rem。代码中没有声明最小宽度；e2e 的手机宽度为 390 × 844（`app.spec.ts:206-225`，断言页面不横向滚动、文章在两条栏之间滚动）。
- 阅读器高度为 `100dvh`，各栏内部滚动（`app.css:471-480`；e2e `an article opens with its text; the bars stay outside what scrolls`）。
- 预算（`docs/design.md` §1.3，CI 校验）：镜像压缩单架构 ≤ 12 MB；空闲 RSS ≤ 25 MB；冷启动 ≤ 300 ms；前端全部 JS + CSS gzip ≤ 92 KiB；规模 500 feeds / 50 万条目、翻页 p95 < 50 ms。组件不展开属性（§1.3 说明）。
- CSP（`src/web/security.rs:9-17`）：管理端 `default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' https: http: data:; media-src https: http:; connect-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'`；公开页 `default-src 'none'; img-src https: http: data:; style-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`。另有 `nosniff`、`Referrer-Policy: no-referrer`、COOP、HSTS（https 时）、`/api/` 默认 `no-store`。
- 图标为 `web/index.html` 中的 SVG sprite（品牌 `i-logo` + Lucide 1.73.0）；网站图标由服务端代取并同源提供，`fetch_favicons` 关闭时显示首字母。
- 正文 HTML 只来自服务端 ammonia 清洗后的 `content_html` / `full_html`（`Article.svelte:216-221`）。
- 公开页面：零 JS、每 IP 每分钟 120 次、按 `Accept-Language` 选中 / 英、`ETag` + `Cache-Control: public, max-age=60, stale-while-revalidate=300`（`docs/design.md` §7.2）。

## 现有内容权威

- 领域术语（zh-CN / en.json）：订阅、订阅源、文件夹、未分类、未读、全部、星标、全文 / 抓取全文 / Feed 原文、原文、专注阅读、异常、已暂停、已停用、出错、等待抓取、代理、直连、跟随默认设置、网络、抓取间隔、公开页面、地址、退订、重新订阅、子源（Releases / Commits / Tags）、设置令牌。`trc('field','文件夹')` 与 `trc('verb','订阅')` 区分同形词。
- 必须保持兼容的服务端字符串：
  - 错误码（见「系统接口」）与 `errorText()` 对其 message 的匹配：`weak_password` 依赖 `/at least/`、`/common|simple/`；`duplicate` 依赖 `/folder/`、`/proxy/`；`no_fulltext` 依赖 `/HTTP (\d{3}…)$/`、`/no article/`；公开页地址错误依赖 message 含 `slug`（`Public.svelte:93`）。
  - 暂停原因固定英文 `paused after {n} consecutive failures`（`reader/status.ts:17`；`lib/model/feeds.ts:25`）。
  - 抓取错误提示依赖 `^HTTP 403\b` 与 `address type not supported`（`status.ts:49-53`）。
  - 系统警告键 `kek_in_data_dir`、`no_https`（`General.svelte:57-60`）。
  - 公开页界面文字中英各一套（`src/public/mod.rs:88-110`）：「订阅这个页面」「分页」「更早的文章」「（无标题）」「还没有文章。新文章抓取后会出现在这里。」「文章导航」「上一篇」「下一篇」「没有了」。
  - 固定文案「Powered by NanoRSS」（管理端与公开页）。
- 已批准的营销 / 内容文案：无（仓库中未发现明确批准的营销文案）。

## 已知未知

- 各界面的使用频率：没有运行时统计或埋点，无法排序。
- `docs/design.md` §10.3 列出 `/login`、`/setup` 路由，但 SPA 按会话阶段显示登录 / 初始化，不读路径；访问 `/login` 登录后会被阅读器替换为 `/unread`。
- `docs/design.md` §8.2 写「在 UI 顶部显示『未启用 HTTPS』警告」，代码中只有「通用」页的 warn Notice（`General.svelte:177`）。
- `/feed/:id`、`/folder/:id` 指向不存在的 id 时的服务端行为（`GET /entries` 返回空列表还是错误）未在前端测试中固定；非数字 id（如 `/feed/abc`）会被当作没有范围参数（见附录缺陷）。
- 实际最小可用宽度：样式未声明下限，未见 < 360 px 的验证记录。
- 浏览器支持矩阵：e2e 在三种引擎运行（`e2e/tests/app.spec.ts:1`），具体版本下限未在文档中给出。
- en.json 之外的语言：无。

## 可达状态清单（供基线原型捕获）

命名 `<screen>-<condition>`。「伪造」指在捕获时拦截该接口返回指定状态码或延迟响应；未写宽度的默认桌面 1360 × 820。

### 启动 / 认证
- `boot-starting` — 任意路径，让 `GET /api/v1/auth/state` 挂起：页面空白，只有读屏「加载中…」。
- `boot-loading-shared` — 已登录，让 `/folders`、`/feeds`、`/counters`、`/settings`、`/proxies` 任一挂起：同样空白。
- `boot-failed` — 伪造 `GET /auth/state` 500：品牌卡片 + 危险 Notice（服务端 message）+「重试」。
- `boot-failed-network` — 伪造 `/auth/state` 网络失败：卡片文案「网络连接失败，请检查网络后重试。」。
- `boot-failed-shared` — 已登录，伪造 `GET /feeds` 500：同上失败卡片。
- `setup-ready` — 新实例（`needs_setup: true`）任意路径。
- `setup-field-errors` — 空表单点「创建账户」：三个字段「请填写…」。
- `setup-password-short` — 密码少于 12 字符后离开字段：「至少需要 12 个字符」。
- `setup-password-same` — 密码与用户名相同：「不能与用户名相同」。
- `setup-busy` — 延迟 `POST /auth/setup`：按钮忙碌。
- `setup-error-token` — 错误令牌（或伪造 422 `invalid_setup_token`）：Notice「设置令牌不正确」。
- `setup-error-weak` — 伪造 `weak_password`（message 含 common）：「密码太常见或太简单」。
- `login-ready` — 已初始化、未登录，任意路径。
- `login-field-errors` — 空表单提交。
- `login-password-shown` — 点眼睛图标：密码明文，按钮按下态。
- `login-busy` — 延迟 `POST /auth/login`。
- `login-error-credentials` — 错误密码：Notice「用户名或密码不正确」。
- `login-error-ratelimited` — 伪造 429 `too_many_attempts` + `Retry-After: 30`：「尝试次数过多，请 30 秒后再试」，按钮 `aria-disabled`。
- `login-error-network` — 伪造登录网络失败。
- `login-after-expiry` — 在阅读器里伪造任一 API 401：直接切到登录卡片（地址不变）。

### 阅读器（桌面 ≥ 75em）
- `reader-ready` — `/unread` 有未读文章，未打开文章：三栏，右栏占位「选择一篇文章开始阅读」+ 三条快捷键提示。
- `reader-blank-noshortcuts` — 关闭「键盘快捷键」后的同一页面：占位无快捷键列表。
- `reader-all` — `/all`：分段「全部」按下，行有已读 / 未读混合。
- `reader-starred` — `/starred`：无分段、无全部已读按钮，标题旁无计数。
- `reader-feed` — `/feed/:id`：两行头部（名称 + 编辑链接；状态 + 分段 + 刷新 + 全部已读）。
- `reader-feed-status-ok` / `-pending` / `-error` / `-paused` / `-disabled` — 订阅字段分别为正常、`last_success_at=null`、`error_count>0`、`enabled=false` + `paused_reason`、`enabled=false` 无原因：状态行文案不同；后两者刷新按钮变为「恢复抓取」。
- `reader-feed-refreshing` — 订阅页点刷新并延迟 `POST /feeds/:id/refresh`：刷新按钮转圈。
- `reader-feed-flash-new` / `-flash-none` / `-flash-resumed` — 刷新返回 `inserted>0` / `0` / 恢复成功：状态行 4 s 显示「已更新，新增 n 篇」/「没有新文章」/「已恢复抓取」。
- `reader-feed-unread-view` — `/feed/:id?view=unread`。
- `reader-folder` — `/folder/:id`（默认未读）及 `?view=all`。
- `reader-title-long` — 订阅名很长：标题单行省略，悬停显示全名提示。
- `reader-list-loading` — 延迟 `GET /entries`：7 行骨架。
- `reader-list-reloading` — 列表已就绪，按 `r` 并延迟 `GET /entries`：旧行保留、刷新按钮转圈。
- `reader-list-error` — 伪造 `GET /entries` 500：「无法加载文章列表」+「重试」。
- `reader-list-error-retrying` — 上一状态点「重试」且仍延迟：重试按钮忙碌、失败块保留。
- `reader-empty-nofeeds` — 没有任何订阅（新账户）：「还没有订阅」+ 两个按钮；侧栏无「订阅」分组。
- `reader-empty-unread` — 有订阅但无未读，`/unread`：「没有未读文章」+「查看全部文章」。
- `reader-empty-all` — `/starred` 无星标或空订阅 `/feed/:id`：「没有文章」。
- `reader-list-more-button` — 有下一页且末尾未停留 600 ms：末尾「加载更多」。
- `reader-list-more-loading` — 滚到底并延迟第二页：「正在加载更早的文章…」。
- `reader-list-more-error` — 伪造第二页 500：「无法加载更早的文章」+「重试」。
- `reader-list-end` — 最后一页：「没有更早的文章」。
- `reader-list-daygroups` — 含今天、昨天、更早日期的文章：粘性日期标签。
- `reader-list-row-variants` — 同一列表含未读、已读、星标、无标题「（无标题）」、无摘要的行。
- `reader-list-selected` — 按 `n` / `p`：高亮行（未打开）。
- `reader-list-row-hover` — 鼠标悬停一行：显示行内星标与「标为已读」按钮。
- `reader-tooltip` — 悬停刷新按钮 450 ms：提示「刷新列表」+ `r`。
- `reader-markall-armed` — 点全部已读图标或按 `Shift+A`：「取消」+「将 n 篇标为已读」，焦点在取消。
- `reader-markall-running` — 确认并延迟 `POST /entries/mark-read`：确认按钮忙碌。
- `reader-markall-disabled` — 当前范围未读数为 0：图标按钮禁用。
- `reader-entry-loading` — 点一行并延迟 `GET /entries/:id`：头部已显示，正文骨架。
- `reader-entry-ready` — 正常文章：工具栏、头部、正文、上下篇卡片、位置 `n / total`。
- `reader-entry-enclosures` — 含附件的文章：「附件」区。
- `reader-entry-nourl` — 没有 URL 的文章：无「全文」「原文」，标题不是链接。
- `reader-entry-nocontent` — 无 `content_html` 无摘要：「（没有正文）」。
- `reader-entry-summary-only` — 无 `content_html` 有摘要：摘要段落。
- `reader-entry-first` / `reader-entry-last` — 列表首 / 末篇：上一篇或下一篇禁用，卡片「没有了」。
- `reader-entry-starred` — 已星标：星标按钮按下态。
- `reader-entry-outoflist` — 在 `/unread` 打开文章后列表重载使其离开列表：位置为空、上下篇禁用。
- `reader-entry-error` — 伪造 `GET /entries/:id` 500（文章在列表中）：头部 +「无法加载这篇文章」+「…下面显示的是列表里的摘要。」+ 摘要。
- `reader-entry-direct-loading` — 直接访问 `/all?entry=<不在第一页的 id>` 并延迟：只有骨架。
- `reader-entry-direct-error` — 同上伪造 404 / 500：只有失败块。
- `reader-entry-fulltext-busy` — 点「全文」并延迟 `POST /entries/:id/fulltext`：按钮转圈。
- `reader-entry-fulltext-on` — 全文返回成功：按钮按下态，元信息「已抓取全文」。
- `reader-entry-fulltext-error` — 伪造 422 `no_fulltext`（message `HTTP 403 …` 或 `no article …`）：「无法抓取全文」+「原网页返回 HTTP 403 …。下面显示的仍是 Feed 提供的内容。」。
- `reader-entry-narrow-toolbar` — 64–75em 或任意使文章栏 < 38rem 的宽度：操作只显示图标。
- `reader-zen` — 打开文章按 `f`：只有文章栏 +「退出专注」。
- `reader-nav-folder-collapsed` — 点文件夹箭头：子项收起。
- `reader-nav-problems` — 至少一个订阅出错或停用：侧栏底部「{n} 个订阅异常」，订阅项带警告 / 暂停图标。
- `reader-nav-count-999` — 未读 > 999：显示 `999+`。
- `reader-toast-error` — 伪造 `PATCH /entries/:id` 500 后点星标：星标回滚，toast 显示错误 + 关闭。
- `reader-theme-light` / `reader-theme-dark` / `reader-theme-system` — 侧栏主题按钮循环；系统深色时 `system` 呈深色。
- `reader-lang-en` — 「通用 → 语言 → English」后的阅读器。
- `reader-high-contrast` / `reader-forced-colors` — 模拟 `prefers-contrast: more` / `forced-colors: active`。

### 阅读器（平板 48–64em，如 900 px）
- `reader-tablet` — 两栏（列表 + 文章），列表头有菜单按钮。
- `reader-tablet-drawer-open` — 点菜单：抽屉 + 遮罩，焦点在当前导航项。

### 阅读器（手机 < 48em，如 390 × 844）
- `reader-phone-list` — `/unread`：只有列表栏，菜单按钮，标题旁无未读数；触屏无行内快捷按钮。
- `reader-phone-drawer-open` — 点菜单：抽屉宽 `min(18rem, 86%)` + 遮罩。
- `reader-phone-article` — 点一行：只有文章栏；顶部「返回列表」、全文图标、专注；底部五格操作栏；无上下篇卡片。
- `reader-phone-article-nourl` — 无 URL 的文章：底栏第四格为空位，顶部无全文。
- `reader-phone-article-first` — 首篇：底栏「上一篇」半透明禁用。
- `reader-phone-article-loading` / `-error` — 同桌面伪造方式，在手机宽度。
- `reader-phone-zen` — 文章中按专注：无「返回列表」，有「退出专注」。
- `reader-phone-empty-nofeeds` — 新账户手机宽度。
- `reader-phone-markall-armed` — 手机宽度布防全部已读。

### 对话框
- `dialog-add-input` — 点侧栏 +：标题「添加订阅」、网址框聚焦、「网络设置」折叠。
- `dialog-add-network-open` — 展开「网络设置」：网络下拉。
- `dialog-add-dropdown-open` — 展开网络下拉菜单（顶层 listbox）。
- `dialog-add-empty-submit` — 空网址按 Enter：「请填写网址或 GitHub 仓库」。
- `dialog-add-busy` — 输入网址并延迟 `POST /feeds/discover`：「查找订阅源」忙碌。
- `dialog-add-candidates` — discover 返回 ≥ 2 个候选：「找到 n 个订阅源」单选 + 文件夹 / 网络 +「返回」「订阅」。
- `dialog-add-subscribing` — 候选步点「订阅」并延迟 `POST /feeds`。
- `dialog-add-github` — 输入 `owner/repo`：「GitHub 仓库 owner/repo」+ 子源药丸 + 文件夹 / 网络，主按钮「订阅」。
- `dialog-add-github-nosources` — 取消全部子源后订阅：服务端 `invalid_sources` 英文原文写在网址字段下。
- `dialog-add-error-invalid` / `-nofeed` / `-fetch` / `-duplicate` / `-repo` / `-private` / `-network` — 伪造 `invalid_url`、`no_feed_found`、`fetch_failed`、409 `duplicate`、`invalid_repo`、`private_repo`、网络失败：对应字段错误。
- `dialog-add-phone` — 手机宽度：底部弹层。
- `toast-added` — 订阅成功：toast「已订阅 X」+「查看」。
- `palette-open` — 阅读器中 `Ctrl+K`：操作 / 转到 / 文件夹 / 订阅分组，第一项高亮。
- `palette-open-with-entry` / `palette-open-zen` — 有打开文章 / 专注中：出现「专注阅读」/「退出专注阅读」。
- `palette-open-problems` — 有异常订阅：出现「异常订阅」。
- `palette-open-settings` — 设置页中打开：无「全部标为已读」「刷新列表」「专注阅读」。
- `palette-filtered` — 输入部分订阅名：过滤结果。
- `palette-empty` — 输入不匹配文本：「没有匹配的订阅或命令」。
- `palette-phone` — 手机宽度：贴顶，无底部按键说明。
- `dialog-help` — 按 `?`：三组快捷键表 + 底部说明。
- `dialog-help-phone` — 手机宽度底部弹层。
- `dialog-bulk-unsub` — 订阅页勾选 < 10 个后点批量「退订」：名单 + 「取消」「退订 n 个订阅」，焦点在取消。
- `dialog-bulk-unsub-gate` — 勾选 ≥ 10 个：多出「输入 n 确认」字段。
- `dialog-bulk-unsub-gate-error` — 输入错误数字后提交：「请输入 n」。
- `dialog-bulk-unsub-busy` — 延迟 `POST /feeds/bulk/delete`：确认按钮忙碌、不可点外关闭。

### 设置框架
- `settings-desktop-default` — 宽屏访问 `/settings`：显示「订阅」分区，导航当前项高亮。
- `settings-nav-unsaved` — 在「通用」改值后切到其他分区：导航「通用」行尾「未保存」。
- `settings-index-phone` — 手机宽度 `/settings`：大标题「设置」+ 三组卡片列表 + 箭头。
- `settings-section-phone` — 手机宽度任一分区：顶部粘性「‹ 设置」。
- `settings-phone-transition` — 手机宽度从索引进入分区 / 返回（捕获过渡中帧需录屏，静态捕获可省略）。

### 设置 · 订阅
- `settings-feeds-ready` — 多个文件夹 + 未分类，各状态行混合。
- `settings-feeds-empty` — 没有任何订阅：「没有匹配的订阅」。
- `settings-feeds-filter-nomatch` — 筛选框输入不匹配文本：「没有匹配的订阅」。
- `settings-feeds-problems` — 点「异常」或访问 `?status=problems`：只列异常订阅，标签带数字徽标。
- `settings-feeds-problems-empty` — 无异常时点「异常」：「没有出错或已停用的订阅」。
- `settings-feeds-folder-filter` — `?folder=<id>` 或下拉选择文件夹；`?folder=none`。
- `settings-feeds-filter-dropdown-open` — 展开文件夹筛选下拉。
- `settings-feeds-group-folded` — 点组名折叠。
- `settings-feeds-row-variants` — 行含 GitHub 标签、「非公开」标签、自定义间隔「每 n 分钟」、代理、「自动抓取全文」、出错原因（红）、暂停原因（黄）、停用行变淡。
- `settings-feeds-row-refreshing` — 行刷新并延迟 `POST /feeds/:id/refresh`。
- `settings-feeds-row-flash` — 行刷新 / 保存成功：名称下一行 4 s 绿色结果。
- `settings-feeds-refreshall-flash` — 点「全部刷新」：页头描述临时为「已将全部订阅加入抓取队列」。
- `settings-feeds-refreshall-toosoon` — 60 s 内再次点击：toast「刚刚已执行过，请稍后再试」。
- `settings-feeds-editor-open` — 点「编辑」或 `?edit=<id>`：正常订阅的编辑器（状态行、表单、测试区说明、退订 / 取消 / 保存）。
- `settings-feeds-editor-error` — 编辑出错订阅：danger Notice（状态 + 403 提示 + 上次成功 / 尝试）。
- `settings-feeds-editor-paused` — 编辑停用订阅：warn Notice，启用开关下「恢复启用会清除自动暂停并立即抓取」。
- `settings-feeds-editor-github` — 编辑 GitHub 子源：地址只读、提示「由 GitHub 仓库决定，不能修改」、无全文开关。
- `settings-feeds-editor-validation` — 清空地址 / UA 含非 ASCII / 间隔 > 1440 后保存：对应字段错误。
- `settings-feeds-editor-url-duplicate` — 伪造 409 `duplicate`：地址字段「已经订阅了这个地址」。
- `settings-feeds-editor-saving` — 延迟 `PATCH /feeds/:id`。
- `settings-feeds-editor-test-running` / `-test-ok` / `-test-invalid` / `-test-http` / `-test-network` — 延迟或伪造 `POST /feeds/:id/test` 返回 `ok`、`error+status`、仅 `status`、仅 `error`。
- `settings-feeds-editor-unsub-armed` — 点「退订」：整行变为说明 +「保留订阅」「确认退订」。
- `settings-feeds-editor-unsub-busy` — 确认并延迟 `DELETE /feeds/:id`。
- `settings-feeds-editor-unsub-failed` — 伪造 DELETE 500：Notice「退订失败」。
- `settings-feeds-receipt` — 退订成功：回执「已退订「X」，文章已删除」+「重新订阅」+ 关闭。
- `settings-feeds-receipt-github` — 退订 GitHub 子源：回执无「重新订阅」。
- `settings-feeds-receipt-bulk` — 批量退订后表顶回执「已退订 n 个订阅，文章已删除」。
- `settings-feeds-picked-partial` — 勾选组内部分行：组复选框半选 +「已选 n 个」，行高亮。
- `settings-feeds-bulkbar` — 勾选任意行：页底批量条「已选 n 个订阅」。
- `settings-feeds-bulkbar-pause-disabled` / `-resume-disabled` — 只勾停用 / 只勾启用的订阅：对应按钮灰。
- `settings-feeds-bulkbar-menu-open` — 展开「移到文件夹」或「网络」菜单。
- `settings-feeds-bulkbar-flash` — 批量动作成功：条内 3.2 s 结果文案。
- `settings-feeds-bulkbar-refreshing` — 延迟 `POST /feeds/bulk/refresh`。
- `settings-feeds-bulkbar-narrow` — 内容宽 < 42rem（如手机）：批量条两行。
- `settings-feeds-phone` — 手机宽度：行两行布局，副行隐藏。

### 设置 · 文件夹
- `settings-folders-empty` — 无文件夹：「还没有文件夹」。
- `settings-folders-ready` — 多个文件夹：首行上移、末行下移禁用。
- `settings-folders-create-error` — 空名称提交「请填写新建文件夹」；同名「已有同名文件夹」。
- `settings-folders-create-busy` — 延迟 `POST /folders`。
- `settings-folders-renaming` — 点重命名：行内输入 +「保存」「取消」。
- `settings-folders-rename-empty` — 清空后保存：输入框红边，不关闭。
- `settings-folders-delete-armed` — 点删除：「其中的订阅会变为未分类」+「取消」「确认删除」。
- `settings-folders-reorder-failed` — 伪造 `PUT /folders/order` 500 后移动：顺序回退 + toast。

### 设置 · GitHub
- `settings-github-loading` — 延迟 `GET /github/token`：无状态行，表单「添加 Token」。
- `settings-github-notoken` — 未配置：「未配置。没有 Token 时仅使用 Atom（最近约 10 条）。」。
- `settings-github-token-valid` — 已配置有效：标签「有效」、Token / 账号 / API 额度、「替换 Token」+「删除」。
- `settings-github-token-invalid` — `state: invalid`：标签「无效」。
- `settings-github-load-error` — 伪造 GET 500：「无法读取 Token 状态」+「重试」，无表单。
- `settings-github-save-busy` / `-save-error` — 延迟 / 伪造 422 `invalid_token`（「GitHub 拒绝了这个 Token」）或 502 `github_unreachable`（英文原文）。
- `settings-github-delete-armed` — 点删除：「之后每个仓库只能取到最近约 10 条」+ 确认。
- `settings-github-repos` / `-repos-empty` / `-repo-private` — 有仓库 chip / 无仓库 / 仓库转私有的警告行。

### 设置 · OPML
- `settings-opml-idle` — 默认拖放区 + 导出行。
- `settings-opml-dragover` — 拖文件到拖放区上：「松开以导入」实线框。
- `settings-opml-importing` — 延迟 `POST /opml/import`：「正在导入…」。
- `settings-opml-done` — 成功：ok Notice 统计 + 失败地址列表（伪造 `failed` 非空）。
- `settings-opml-error-type` / `-error-size` / `-error-server` — 选非 .opml/.xml、> 2 MiB 文件、伪造 422 `invalid_opml`。

### 设置 · 公开页面
- `settings-public-loading` — 延迟 `GET /collections`：两组骨架。
- `settings-public-error` — 伪造 500：「无法加载公开页面的设置」+「重试」。
- `settings-public-new` — 尚无集合：地址空、地址行「未公开」、「打开公开页」禁用、无「随机地址」。
- `settings-public-live` — 已发布：地址行可复制 / 打开，页头「打开公开页」可用。
- `settings-public-off` — 已保存但「公开这个页面」关闭：五行变淡、按钮禁用。
- `settings-public-feeds-off` — 关闭「提供订阅源」：RSS / Atom / JSON Feed 行「未公开」。
- `settings-public-members` — 文件夹勾选（子项禁用「随文件夹」）、非公开仓库「仓库非公开」、停用订阅「已停用，不会输出」、未分类半选。
- `settings-public-dirty` — 改任一项：保存条浮起「有未保存的修改」。
- `settings-public-saving` — 延迟 `PATCH /collections/:id`。
- `settings-public-slug-error` — 输入非法地址（模式错误）或伪造 `slug_taken`：地址字段错误。
- `settings-public-rotate-armed` — 点「随机地址」：「旧链接会立即失效」+「更换地址」。
- `settings-public-copied` — 点复制：图标变勾。
- `settings-public-copy-failed` — 拒绝剪贴板权限：toast「无法复制，请手动选中地址复制」。
- `settings-public-phone` — 手机宽度：地址行两行、控件占满行。

### 设置 · 代理
- `settings-proxies-empty` — 无代理：只有空表格框和页注。
- `settings-proxies-ready` — 多个代理，其一「默认」，有「已设置密码」。
- `settings-proxies-add` — 点「添加代理」：表单（必填说明、协议分段、端口 1080）。
- `settings-proxies-edit` — 点编辑：表单标题「编辑代理」，密码提示「留空则保留原密码」。
- `settings-proxies-edit-clearing` — 有密码时点「清除密码」：密码框禁用，按钮变「撤销」，提示「保存后清除原密码」。
- `settings-proxies-form-errors` — 空名称 / 主机 / 端口越界提交。
- `settings-proxies-saving` — 延迟 POST / PATCH。
- `settings-proxies-test-running` / `-test-ok` / `-test-failed` — 延迟或伪造 `POST /proxies/:id/test`。
- `settings-proxies-delete-armed` — 点删除：「取消」「确认删除」。
- `settings-proxies-delete-inuse` / `-delete-inuse-default` — 伪造 409 `in_use`：行下 Notice（非默认 / 默认两种文案）。

### 设置 · 通用
- `settings-general-ready` — 系统状态已读到。
- `settings-general-status-loading` — 延迟 `GET /system/status`：无「系统」分组。
- `settings-general-status-error` — 伪造 500：系统分组内「无法读取系统状态」+「重试」，备份行仍在。
- `settings-general-warnings` — 伪造 `warnings: ['kek_in_data_dir','no_https']`：两条 warn Notice。
- `settings-general-dirty` — 修改每页文章数：保存条浮起。
- `settings-general-validation` — 每页文章数填 5：「请输入 10–100 之间的整数」。
- `settings-general-saving` — 延迟 `PATCH /settings`。
- `settings-general-lang-open` — 展开语言下拉。
- `settings-general-backup-busy` / `-backup-done` — 延迟 / 成功 `POST /system/backup`：说明行「已备份到 backups/…（size）」。

### 设置 · 账户
- `settings-account-ready` — 表单 + 当前登录用户名 +「退出登录」。
- `settings-account-wrong-password` — 伪造 `wrong_password`：当前密码字段错误。
- `settings-account-weak` — 新密码 < 12 或与用户名相同：字段错误。
- `settings-account-saving` — 延迟 `POST /auth/password`。
- `settings-account-changed` — 成功：ok Notice「密码已修改，其他会话已退出」。
- `settings-account-logout-failed` — 伪造 `POST /auth/logout` 500：toast。

### 全局反馈
- `toast-single` / `toast-stacked` — 一条 / 多条错误 toast。
- `toast-over-dialog` — 对话框打开时触发 toast（如批量退订失败）：toast 在对话框之上。
- `toast-phone` — 手机宽度 toast 位置（底部上移）。
- `confirm-armed-row` — 任一行内原地确认（文件夹 / 代理删除），说明文字在 < 48em 隐藏。
- `tooltip-truncated` — 悬停被截断的订阅名 / 地址行。

### 公开页面（服务端渲染）
- `public-page-ready-zh` / `public-page-ready-en` — `/p/{slug}`，`Accept-Language: zh-CN` / `en`。
- `public-page-empty` — 成员无文章：「还没有文章。新文章抓取后会出现在这里。」。
- `public-page-paged` — 文章 > 30 条：底部「更早的文章」；访问 `?before=` 的第二页。
- `public-page-no-formats` — `publish_feeds` 与 `publish_opml` 皆关：页头无格式导航。
- `public-page-opml-only` — 只开 `publish_opml`：导航只有 OPML。
- `public-page-show-title` / `-show-summary` / `-show-full` — 三种 `show_content`。
- `public-page-hide-source` — `hide_source_urls` 开 / 关：来源名是否为链接。
- `public-page-dark` — `prefers-color-scheme: dark`。
- `public-page-narrow` — 宽度 < 56em 与 < 37.5em。
- `public-entry-ready` — 单篇页（show_content 为 summary / full）：返回链接、来源、标题、元信息、内容、上下篇卡片。
- `public-entry-edge` — 最新 / 最旧一篇：一侧卡片「没有了」。
- `public-404` — 关闭的集合、未知 slug、未知路径 / 查询参数、`show_content=title` 的单篇地址：纯文本 `not found`。
- `public-429` — 同一 IP 一分钟内 > 120 次：纯文本 `too many requests`。
