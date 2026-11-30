# NanoRSS UI 原型评审说明

状态：**needs-review**（等待用户评审；未获批准前不改动 `web/` 生产代码）。
原型：`designs/nanorss/index.html`（应用，29 个状态）、`designs/nanorss/public.html`（公开集合页，2 个状态）。
现状审计：[capabilities.md](capabilities.md)。

## 预览

```sh
python .agents/skills/prototype-first-ui/scripts/pfui.py serve designs/nanorss --port 8765
```

- 评审台（Sheet 视图同时展示所有状态的手机与桌面宽度）：`http://127.0.0.1:8765/__pfui/review.html`
- 单个状态：`http://127.0.0.1:8765/index.html?state=<id>`，暗色加 `&theme=dark`。
- 所有数据均为合成数据（`fixtures.js`，域名都是 `*.example`，时钟固定在 2026-11-30 14:40 UTC+8）。

| 分组 | 状态 id |
|---|---|
| 阅读 | `reader` `reader-list` `reader-feed-error` `reader-feed-paused` `reader-mark-all` `reader-caught-up` `reader-first-run` `reader-loading` `reader-error` `reader-nav-open` `help` |
| 添加订阅 | `add` `add-found` `add-github` `add-failed` |
| 设置 | `settings-feeds` `settings-feeds-errors` `settings-feed-edit` `settings-folders` `settings-github` `settings-collections` `settings-collection-edit` `settings-proxies` `settings-opml` `settings-general` `settings-account` |
| 认证 | `login` `login-limited` `setup` |
| 公开页 | `public.html?state=public` `public.html?state=public-empty` |

## 方向

安静、偏阅读的工具界面：沿用现有暖色调，正文优先，界面元素退后。
- 字体：系统无衬线；正文 17px，行高 1.8，行宽 40rem。
- 间距：4px 网格。
- 强调色：只有一个铁锈橙；状态色只用于状态。
- 动效：只有 120/200ms 的淡入，遵守 `prefers-reduced-motion`。
- Token 在 `designs/nanorss/styles/tokens.css`，以现有 `web/src/styles/base.css` 的变量名为基础扩展。

## 相对现状的改动

1. **图标**：用一套 SVG 线性图标替换 ☰ ↻ ← ★ ! 等文字字形，渲染不再受字体影响。
2. **添加订阅**：侧栏顶部「添加订阅」在阅读器里打开对话框，不再跳到设置页。
   - 同一个输入框接受 Feed 地址、网站首页（发现多个源时让用户选）或 `owner/repo`（自动识别为 GitHub，勾选 Releases/Commits/Tags）。
   - 文件夹和网络设置在添加时一并选择。
3. **订阅异常可见**：
   - 侧栏底部显示「N 个订阅异常」，直达设置里的「异常」筛选。
   - 在单个订阅范围内，列表顶部显示状态条：出错次数、最后错误、下次抓取时间，以及「立即刷新 / 恢复抓取 / 编辑订阅」。
   - 服务端的暂停原因 `paused after {n} consecutive failures` 在前端译为「已暂停：连续失败 n 次后自动暂停」；无法识别的原因原样显示。
4. **全部已读**：列表内的确认条写明范围和篇数（「将「未读」中的 1,421 篇未读文章标为已读？」）。
   - 不提供撤销，因为 API 没有按范围撤销的接口。
5. **文章列表**：按日期分组（今天/昨天/日期）；每个范围都有「未读 / 全部」切换；已读条目降低对比度但仍可读。
6. **移动端**（≤767px）：
   - 单栏；侧栏变为抽屉。
   - 文章页底部有操作栏（上一篇/下一篇/已读/星标/原文）。
   - 对话框变为底部弹出层。
7. **设置**：
   - 左侧导航按「内容 / 分享 / 系统」分组，移动端变为横向滚动标签。
   - 订阅页支持按标题或网址筛选，以及「全部 / 异常」切换；编辑在行内展开。
   - 已暂停的订阅显示「恢复抓取」，不再是禁用的刷新按钮。
8. **公开集合编辑**：输出链接（网页/RSS/Atom/JSON Feed）可以复制；成员用文件夹/订阅树选择；底部固定保存条，有未保存改动时提示。
9. **代理**：删除正在使用的代理时，就地显示 `in_use` 错误，说明有多少订阅在用。
10. **登录限流**：429 时显示倒计时，提交按钮禁用。
11. **对比度修复**：现有暗色主按钮是白字配 `#fb923c`，对比度约 2.26:1。原型在暗色下用深色字（`--on-accent: #1a0f08`）。
    - 两套主题的所有文字配色已计算，均 ≥ 4.5:1；控件边框 ≥ 3:1。
12. **焦点**：
    - 对话框打开时焦点移入，关闭时回到触发它的控件（找不到时回到选中的文章）。
    - 在已聚焦的链接或按钮上按 Enter，保持原生行为。

## 新增文案（草稿，需确认）

原型里不在现有生产代码中的界面文字，在 `designs/nanorss/content-inventory.json` 里标为
`agent-generated-task-copy` / `draft copy, pending user review`，共约 120 条。主要有：

- 状态条：「出错 3 次：…」「已暂停：连续失败 10 次后自动暂停」「下次 40分钟后」「正常 · 12分钟前更新」「2 个订阅异常」。
- 确认与错误：「将「未读」中的 1,421 篇未读文章标为已读？」「无法加载文章列表」「网络连接失败，请检查网络后重试。」「无法订阅这个地址」「尝试次数过多，请 60 秒后再试」。
- 说明文字：
  - 代理：「代理不可用时，使用它的订阅会抓取失败，不会改用直连。」
  - GitHub Token 建议：fine-grained、只读公开仓库、90–180 天。
  - 公开集合：「把选定订阅的文章以只读网页和 RSS / Atom / JSON Feed 发布在 /p/地址 下，不需要登录。」
  - 首次使用：「添加 Feed 地址、网站首页或 GitHub 仓库，也可以从其他阅读器导入 OPML。」

## 自查（批评评分，0–2）

| 维度 | 分 | 依据 |
|---|---|---|
| 任务清晰 | 2 | 阅读器主操作（打开文章、全部已读、添加订阅）首屏可见 |
| 层级 | 2 | 每栏一个焦点；文章标题与正文层级明确 |
| 布局与节奏 | 2 | 4px 网格；1440/720/390 截图无横向溢出（720 宽实测 `scrollWidth` 不超出） |
| 字体 | 2 | 6 级字号；正文行宽 40rem；数字用 tabular-nums |
| 色彩与对比 | 2 | 计算结果见上；暗色主按钮问题已修 |
| 状态与反馈 | 2 | 31 个状态均可通过 URL 直达；加载、空、错误、暂停、限流、首次使用都已设计 |
| 交互与无障碍 | 1 | 键盘快捷键与对话框焦点已实测；**读屏软件未测**，没有「跳到文章列表」链接 |
| 内容 | 2 | 内容审计通过（587 条全部分类）；新文案已标为草稿 |
| 平台适配 | 2 | 桌面三栏，移动端抽屉、底部操作栏、底部弹出层 |
| 工艺与一致性 | 2 | 单一图标集；统一的圆角、阴影、控件高度 |
| 韧性 | 1 | 超长标题、RTL 阿拉伯语、999+ 未读、空列表都已覆盖；**极大列表的性能与虚拟滚动未验证** |

平均 1.82，没有 0 分。

## 已运行的检查

- `pfui.py check designs/nanorss`：0 错误；145 条警告全部是 `data-*` 元数据的软提示。
- `content_audit.py check`：通过，587 条已分类字符串。所有状态都是在 1440×900 下从渲染后的 DOM 采集的。
- `node --check designs/nanorss/app.js`：通过。
- ego-browser 截图：
  - 1440 亮色：所有状态。
  - 1440 暗色：`reader`、`reader-error`、`reader-feed-paused`、`settings-general`。
  - 720：`reader`、`settings-feed-edit`。
  - 390：`reader`、`reader-list`、`reader-nav-open`、`add-failed`、`settings-feeds`、`setup`、`public`。
  - 公开页：`public` 390 亮色、1440 暗色。
- 键盘实测：`j` `k` `s` `?` `Esc` `Shift+A` `g s`、Tab 焦点环、添加订阅对话框的 Enter 打开 / Esc 关闭与焦点恢复。

## 未验证

- 读屏软件（NVDA/VoiceOver）的实际朗读。
- 暗色主题下没有逐个状态截图；暗色对比度是按 token 计算的。
- `public-empty` 状态只做了内容采集，没有截图。
- 极大数据量下的列表性能；生产实现的前端体积预算（≤ 60 KiB gzip）。
- 原型用的是静态合成数据，没有接真实 API。

## 批准后的实施范围（预告，未开始）

按批准的版本改写 `web/src` 的组件和样式；接口不变。
唯一的行为差异是添加订阅改为对话框，以及暂停原因的本地化映射。
