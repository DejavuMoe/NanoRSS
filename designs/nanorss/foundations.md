# NanoRSS 设计基础（基线，按生产提取）

本文件记录生产界面**现在是什么**，不是提议。它由 prototype-first-ui v4 的 adopt 流程从生产代码提取：
令牌的唯一来源是 `web/src/styles/tokens.css`，样式是 `web/src/styles/app.css`，公开页样式是
`src/public/style.css`。原型 `styles/` 下的三份是构建时复制的快照（`capture/build.mjs`），不是第二份令牌。
发现的不一致与缺陷不在这里修，列在 `docs/ui/audit-2026-12.md`。

## 意图与范围

- 用户：自托管实例的唯一所有者，每天多次打开，主要任务是读未读文章；管理订阅是低频任务。
- 界面模式：阅读器与设置都是 Operate（操作型）；公开页面是 Read（只读阅读）。
- 平台：桌面浏览器（三栏）、平板（两栏 + 抽屉）、手机浏览器（单栏轮换）。没有原生客户端。
- 不做：营销页、横幅、插图、品牌色。

## 方向（生产现状，一句话）

「安静的工具」：石墨单色，墨色是唯一的强调，颜色只用于状态；系统字体；低密度；只有出现或移动的东西才有动效。

| 维度 | 字体 | 颜色 | 密度与间距 | 形状与层次 | 动效 | 图像 |
|---|---|---|---|---|---|---|
| 现状 | 系统无衬线（含 PingFang / 微软雅黑 / Noto Sans SC），等宽用于地址与 UA | 中性灰面 + 近黑墨；danger / warn / ok 三种状态色 | 4px 网格；控件 32px，触屏统一 44px | 三档圆角 4 / 6 / 10，同心规则；只有浮层有阴影 | `--ease` 单一曲线，120 / 200 / 320ms；有减弱动效分支 | 只有站点图标与字母方块，没有插图 |

## 每个界面都成立的规则（可检查）

- **有含义的颜色**：`--danger` = 失败 / 不可逆操作；`--warn` = 已暂停 / 需要注意；`--ok` = 正常 / 成功结果。墨色（`--primary` = `--ink`）只用于主按钮、未读点、当前项。没有品牌色。
- **圆角随层级**：部件 4px，控件和行 6px，容器和浮层 10px；容器内控件间隙 4px 时同心（10 = 6 + 4）。
- **同一行的控件同高**：`--control-h`（32px）；行内动作 `--control-h-sm`（28px）；触屏全部 44px。
- **数字与时间**：列表时间今天显示 `HH:mm`，更早显示日期；设置表格用相对时间（「1分钟前」「前天」「20天前」）；文章头用 `YYYY年M月D日 HH:mm`。计数超过 999 显示 `999+`（侧栏）。
- **反馈只有一套**：原地确认（`Confirm`，按钮变成「取消 / 确认」）、结果写在动作发生的位置（flash，约 4 秒）、只有结果无处可放时才用 toast。
- **不动的东西**：状态颜色切换立即生效；键盘触发的导航、列表加载更多、计数变化都不做动画。

## 令牌与来源

- 令牌源：`web/src/styles/tokens.css`（CSS 自定义属性；暗色写两遍：系统偏好与显式选择）。`web/src/styles/tokens.test.ts` 约束 `app.css` 不写原始值。
- 原型：`designs/nanorss/`，规格页 `system.html` 直接读取渲染后的令牌值。
- 图标：`web/index.html` 内联 sprite（Lucide 1.73.0，ISC；`i-logo` 为品牌标志）。

## 视觉语言（摘自令牌）

- 颜色角色：`--canvas`（应用底、侧栏）、`--surface`（列表与文章）、`--raised`（对话框与浮层）、`--sunken`（代码、分段控件轨道、骨架）、`--selected`（选中行）。文字三级：`--ink`、`--ink-2`、`--ink-3`；文章正文 `--read-ink`（暗色下比标题暗一级）。
- 字号阶梯：12 / 13 / 14（控件、导航、列表）/ 15（列表标题）/ 17（正文）/ 18 / 22 / 30（文章标题）。字重 400 / 500 / 600 / 700。行高 1.3 / 1.4 / 1.5 / 1.6 / 1.75。正文行宽 `--measure` 42rem。
- 间距：0.5 / 1 / 1.5 / 2 / 2.5 / 3 / 4 / 5 / 6 / 8 / 10 / 12 / 16（× 4px）。
- 动效：`--ease: cubic-bezier(0.2, 0, 0, 1)`；`--t-fast` 120ms（按下、小指示）、`--t-med` 200ms（浮层出现、控件内移动）、`--t-slow` 320ms（手机设置层级滑动）。`prefers-reduced-motion: reduce` 下移动全部去掉。
- 断点：75em（文章栏工具只显示图标）、64em（导航变抽屉）、48em（列表与文章轮换；设置变两级栈）；容器查询 38rem / 42rem / 30rem。

## 组件（生产来源）

| 组件 | 来源 | 状态 |
|---|---|---|
| 按钮 `.btn`（primary / danger / danger-solid / quiet / sm / lg / block） | `app.css`，各页面 | 默认、悬停、按下、忙碌（`aria-busy` + spinner）、禁用 |
| 图标按钮 `.iconbtn` | `ui/IconButton.svelte` | 同上 + 提示（`data-tip`、快捷键） |
| 分段 `.seg`、标签页 `.tabs` | `ListPane.svelte`、`Feeds.svelte` | 选中药丸移动（减弱动效下不移动） |
| 下拉 `.dd` | `ui/Dropdown.svelte` | 关闭、打开（顶层 listbox） |
| 输入 `.input`、`.textarea`、`.affix`、开关 `.switch`、复选 `.box` | `ui/Field.svelte`、`SwitchRow.svelte` | 默认、聚焦、错误、禁用 |
| 状态 `.status`、标签 `.tag` | `ui/Status.svelte` | ok / warn / danger / 待抓取 |
| 通知 `.notice` | `ui/Notice.svelte` | danger / warn / ok |
| 原地确认 | `ui/Confirm.svelte` | 未布防、已布防（400ms 内忽略按下）、执行中 |
| 空状态 `.empty`、失败块 `Failure` | `ListPane.svelte`、`ui/Failure.svelte` | — |
| 文章行 `.entry` | `ListPane.svelte` | 未读、已读、选中、悬停（行内动作）、星标 |
| toast | `ui/Toasts.svelte` | 单条、多条 |

## 验证与已知差异

- 基线原型由 `capture/capture.spec.ts` 从运行中的生产实例逐状态抓取，`capture/build.mjs` 组装。原型与生产的逐对截图对比见 `docs/ui/audit-2026-12.md`。
- 抓取不保留：悬停、焦点环、动画中间帧、`:focus-visible` 等只在交互时出现的样式；相对时间以抓取时刻为准。
