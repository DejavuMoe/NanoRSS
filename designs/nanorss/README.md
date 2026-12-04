# NanoRSS 基线原型

这是按 prototype-first-ui v4 的 **adopt**（Lifecycle H）从生产界面重建的基线：它画的是产品**现在的样子**，
不是改进稿。之后的界面改动先改这里，评审批准后再进生产（`AGENTS.md`「UI changes」）。

## 打开

```sh
python .agents/skills/prototype-first-ui/scripts/pfui.py serve designs/nanorss
# 评审台：http://127.0.0.1:8765/__pfui/review.html
```

| 页面 | 内容 |
|---|---|
| `index.html` | 阅读器、对话框（添加订阅、命令面板、快捷键）、手机宽度的列表 / 抽屉 / 文章 |
| `settings.html` | 设置各分区，含空、加载、失败、编辑、批量、原地确认、手机宽度 |
| `auth.html` | 初始化、登录、限速、启动失败 |
| `public-page.html`、`public-entry.html` | 服务端渲染的公开页面（无脚本） |
| `system.html` | 规格页：令牌从渲染结果读取，组件样例取自上面各页的生产 DOM |

参数：`?state=<名称>`、`&theme=dark`、`&motion=reduce`。宽度在评审台里切换；名称以 `-phone` 结尾的状态是在
390 × 844 下抓取的（设置和阅读器在手机上由脚本切换布局，DOM 本身不同）。

## 怎么来的

- `capture/capture.spec.ts`：在 WSL 里启动一个空的 NanoRSS 和一个合成订阅源服务，用 Playwright 走过每个状态，
  记录渲染后的 DOM（表单值写回属性）和亮 / 暗两套截图。慢响应和失败响应用 `page.route` 制造；数据全部是
  `capture/fixtures.ts` 里编造的（`demo` 与最坏情况）。
- `capture/build.mjs`：把每个状态写成页面里的一个 `<template>`，`app.js` 按 `?state=` 盖章显示；同时把生产样式
  （`web/src/styles/*.css`、`src/public/style.css`）复制到 `styles/`。
- `capture/shoot.spec.ts`：对原型的每个状态截图，用 `pfui.py compare` 与生产截图逐对比较。

重新抓取（同步，Lifecycle G）：

```sh
# WSL 构建镜像里（见 memory / docs：linux-task.ps1 -Mode build）
pnpm -C web build && cargo build --locked
ln -sfn ../../../e2e/node_modules designs/nanorss/capture/node_modules
cd e2e && pnpm exec playwright test -c ../designs/nanorss/capture/capture.config.ts
# 把 capture/out 复制回 Windows 后
node designs/nanorss/capture/build.mjs
```

## 已知差异（原型无法重现的部分）

- 悬停、焦点环、按下态、动画中间帧不在静态抓取里；对话框在原型中由 `showModal()` 打开，初始焦点落在第一个可聚焦元素
  （生产落在输入框）。逐对比较里剩下的 0.01–1.2% 差异全部来自这一点。
- 相对时间（「1分钟前」「今天 00:31」）以抓取时刻为准。
- 原型里的链接只在目标地址也被抓取过时才跳转（`routes.js`）：优先跳到以该地址命名的状态（`/settings/feeds` →
  `settings-feeds`）；宽度 < 48em 时只跳到 `-phone` 状态，宽屏只跳到宽屏状态，免得出现产品里不存在的混合布局；
  宽屏的 `/settings` 和产品一样打开第一个分区。只重写 `routes.js`（不动页面和样式）：
  `node designs/nanorss/capture/build.mjs --routes-only`。
- 公开页面按 `prefers-color-scheme` 切换暗色，`?theme=` 对它无效。
