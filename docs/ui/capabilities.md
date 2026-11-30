# 当前 UI 能力与状态（审计）

基于 `master`（`901207d`）的生产代码整理，只记录已有行为，不含设计提议。提议见
[nanorss-review.md](nanorss-review.md)。

## 用户与主要任务

- 单一用户（自托管实例的所有者）。首次启动用一次性设置令牌创建账户，之后以用户名/密码登录。
- 主要任务：阅读未读文章；管理订阅、文件夹；订阅 GitHub 仓库的 Releases / Commits / Tags；
  通过代理抓取；把选定订阅发布为公开集合；导入/导出 OPML；备份。

## 界面

| Surface ID | 路由 | 用途 | 主要操作 | 证据 |
|---|---|---|---|---|
| reader | `/unread` `/all` `/starred` `/feed/:id` `/folder/:id`，`?view=all`，`?entry=:id` | 三栏阅读 | 切换范围、打开文章、标记已读/星标、全部已读、刷新 | `web/src/routes/Reader.svelte`、`components/{Sidebar,EntryList,EntryView}.svelte` |
| help | 阅读器内对话框（`?`） | 快捷键列表 | 关闭 | `components/Help.svelte`、`lib/keyboard.ts` |
| settings-* | `/settings/{feeds,folders,github,collections,proxies,opml,general,account}`；无分区时跳转 `/settings/feeds` | 管理 | 见下方系统接口 | `routes/Settings.svelte`、`routes/settings/*.svelte` |
| login | 未登录时 | 登录 | 提交用户名/密码 | `routes/Login.svelte`、`POST /api/auth/login` |
| setup | 未初始化时 | 创建账户 | 提交设置令牌、用户名、密码 | `routes/Setup.svelte`、`POST /api/auth/setup` |
| public-collection | `/p/{slug}`（服务端渲染，无 JS） | 公开集合只读页 | 订阅 RSS/Atom/JSON Feed、翻页 | `src/public/mod.rs`、`src/web/public.rs` |

## 领域对象与术语

| 对象 | 用户可见字段/取值 | 允许的操作 | 规则 | 证据 |
|---|---|---|---|---|
| 订阅 Feed | 标题、URL、站点、文件夹、抓取间隔（自适应或固定）、网络（跟随默认/直连/指定代理）、启用、错误次数与最后错误、未读数 | 添加（含发现）、编辑、刷新、全部刷新、删除 | 连续失败达到阈值后服务端自动停用，原因字符串为 `paused after {n} consecutive failures` | `src/web/feeds.rs`、`docs/design.md` |
| 文件夹 | 名称、顺序 | 创建、重命名、排序、删除（订阅变为未分类） | — | `/api/folders` |
| 文章 Entry | 标题、作者、发布时间、来源订阅、摘要、已净化正文、附件、已读、星标 | 标记已读/未读、星标、按范围全部已读 | 正文仅渲染经 ammonia 净化的 HTML；按范围全部已读没有撤销接口 | `/api/entries*`、`AGENTS.md` |
| GitHub Token | 掩码、账号、额度 | 校验并保存、删除 | 加密存储，从不回显明文 | `/api/github/token` |
| GitHub 仓库 | owner/repo、子源 Releases/Commits/Tags | 订阅 | 私有仓库的订阅不能加入公开集合（`private_feed`） | `/api/github/repos`、`src/web/collections.rs:116` |
| 代理 | 名称、类型、地址、是否有密码、默认、使用数 | 添加、编辑、测试、删除 | 使用中的代理不能删除；代理失败时不回退直连 | `/api/proxies*`、`src/safehttp/` |
| 公开集合 | 名称、slug、描述、成员（订阅/文件夹）、输出内容、条数、发布状态 | 新建、编辑、换随机地址、删除 | 不公开阅读状态/星标/错误/代理 | `/api/collections*`、`src/public/` |
| 设置 | 默认抓取间隔、默认代理、已读/未读保留天数、tombstone 天数、键盘快捷键、打开即已读、每页条数 | 保存 | — | `/api/settings`、`web/src/lib/api/types.ts:132` |
| 系统状态 | 版本、数据库大小、警告（如 `kek_in_data_dir`） | 备份 | — | `/api/system/*` |

## 状态矩阵

| 界面/流程 | 就绪 | 加载 | 空 | 错误 | 禁用 | 权限/离线 | 进度/取消/重试 |
|---|---|---|---|---|---|---|---|
| 文章列表 | 列表 | 加载文字 | 空列表提示 | `role="alert"` 横幅 | — | 401 跳转登录 | 刷新按钮 |
| 文章详情 | 正文 | 加载 | — | `role="alert"` 横幅 | — | — | — |
| 订阅抓取 | 正常 | — | — | 侧栏 `!` 标记（`抓取出错`/`已暂停`） | 已暂停的订阅 | 代理不可用即失败 | 单个/全部刷新 |
| 登录 | 表单 | 提交中 | — | 错误文本 | — | 失败过多返回 429 `too_many_attempts` | — |
| 公开页 | 列表 | — | 无文章 | 404；限流 429 + `Retry-After` | 未发布即 404 | 无需登录 | 分页 |

## 系统接口

`src/web/mod.rs:126-167`：`/api/auth/*`、`/api/counters`、`/api/folders*`、`/api/feeds*`（含 `discover`、
`refresh`）、`/api/entries*`（含 `mark-read`）、`/api/proxies*`（含 `test`）、`/api/github/{token,repos}`、
`/api/collections*`、`/api/settings`、`/api/opml/{export,import}`（导入上限 2 MiB，`src/opml.rs:12`）、
`/api/system/{status,backup}`、`/healthz`、`/p/{slug}`、`/p/{slug}/{file}`。

## 交互与无障碍

- 键盘：`j/k`、`n/p`、`o`/`Enter`、`v`、`m`、`s`、`Shift+A`、`r`、`g u|a|s`、`?`、`Esc`（`web/src/lib/keyboard.ts`）。
  焦点在链接/按钮上时 `Enter` 保持原生行为。
- 标签：图标按钮用字形（☰ ↻ ← ★ !）加 `aria-label`；错误横幅 `role="alert"`，提示 `role="status"`。
- 主题：亮/暗/跟随系统（`web/src/lib/theme.ts`）。

## 平台与运行约束

- 前端 gzip 预算 ≤ 60 KiB（`docs/design.md` §1.3）。SPA 由 rust-embed 嵌入，严格 CSP。
- 公开页零 JavaScript。

## 已有的内容依据

- 领域术语：订阅、文件夹、未读、全部、星标、公开集合、代理、直连、OPML、Releases/Commits/Tags。
- 需要保持兼容的服务端字符串：暂停原因 `paused after {n} consecutive failures`、错误码 `too_many_attempts`、
  `in_use`、`too_many_members`。
- 明确批准的营销文案：无。

## 已知问题（审计发现）

- 暗色主题主按钮：白字配 `#fb923c`，对比度约 2.26:1，低于 4.5:1。
- 图标使用文字字形，渲染随字体变化。

## 未知

- 网络文件系统检测未实现（设计文档已列为待办）。
