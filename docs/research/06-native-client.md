# 跨平台客户端：可行性与技术选型

> 日期：2026-12-01
> 状态：**路线图条目，暂不实施**。本文只记录评估结论与开工前提，不代表已排期。
> 输入：3 份 Codex 子代理调研（MyGo、NSH、同步协议与认证）+ 主控对仓库年龄、版本、PR 状态和贡献者分布的一手核实。
> 未验证：两个候选框架的移动端都没有在真机或模拟器上跑过；协议调研的子代理出网受限，客户端兼容性清单只能当线索。

## 0. 结论

| 问题 | 结论 |
|---|---|
| 难度 | 中等偏上。界面不难，成本在五个平台的打包、签名、CI，以及后端缺少原生客户端可用的认证 |
| 认证 | 账号密码登录一次，换取按设备的 API 令牌；客户端不保存密码，不复用 cookie 会话 |
| 技术栈 | MyGo 与 NSH 之间选 **NSH**；两者都只有约两个月历史，开工前先做两周 spike |
| 仓库 | 放进本仓库（monorepo），客户端 CI 与版本号独立于服务端 |

## 1. 现状与缺口

- `/api/v1` 只认 cookie 会话；写请求还要 `X-CSRF-Token`，并且 `Origin` 必须等于 `BASE_URL`（`src/web/auth.rs` 的 `origin_guard` 与 `require_session`）。原生客户端只能伪造浏览器行为才能调用，且无法按设备撤销。
- 没有面向离线的增量同步接口。现有 `/entries` 的游标分页够在线客户端使用；离线阅读是否够用尚未逐项核对。
- 设计文档计划的 v0.2 Google Reader 兼容层面向第三方客户端，与自有客户端是两条线：GReader 凭据是用户级的，不能按设备撤销，不能替代下面的设备令牌。

## 2. 认证方案：设备令牌

| 项 | 设计 |
|---|---|
| 换取 | `POST /api/v1/auth/token`，提交用户名、密码、设备名；令牌只在响应里出现一次；复用现有登录限速与 Argon2 并发上限 |
| 存储 | 新表只存令牌的 SHA-256，附设备名、创建时间、最近使用时间 |
| 校验 | 带 `Authorization: Bearer` 的请求跳过 CSRF 与 `Origin` 校验（浏览器不会自动附带该头，不存在 CSRF 面）；cookie 路径保持不变 |
| 管理 | 设置页列出并撤销设备；修改密码时撤销全部令牌 |
| 可选 | Web 设置页生成令牌并以二维码配对，移动端免输密码 |
| 客户端 | 令牌存入系统钥匙串（Keychain、Keystore、Credential Manager、libsecret） |

这部分无论选哪个框架都要做，开工时需同步更新 `docs/design.md` §8 与 §14。

## 3. 候选框架

| 维度 | MyGo（`egoist/mygo`） | NSH（`longbridge/nsh`） |
|---|---|---|
| 语言 | Go，与后端无法共享代码 | Rust / TSX，可进同一 Cargo workspace |
| 年龄与版本 | 2026-09-26 建仓，v0.10.0 | 2026-10-14 建仓，v0.7.2 |
| 维护 | 一人占 52% 提交，231 个未关闭 issue | Longbridge 团队，前两人占 56% 提交，56 个未关闭 |
| 许可 | MIT | Apache-2.0（与本项目一致） |
| 移动端 | 2026-11-17 合入，官方 showcase 没有上架案例 | iOS、Android 有打包与上架流程；Android 的公开数据最少 |
| 正文渲染 | 原生富文本把表格拍平，完整渲染需要内嵌 webview | `TextView` 原生渲染 HTML，含表格、代码块、图片 |
| 钥匙串、SQLite、后台拉取 | 内置 | 没有，需要用 Rust 扩展自行接入 |
| 自定义 CA / 自签名证书 | 未调研 | 没有对应接口 |
| 破坏性变更 | 最近 6 个 minor 中 4 个有 | 4 个版本有；兼容承诺尚未对任何版本生效 |
| 桌面包体（hello world） | 约 9–11 MiB | Rust 约 6–11 MB，TSX 约 9.5–12.4 MB |

选 NSH 的理由：

- **同语言**：缺的钥匙串、SQLite、自定义 CA 可以用 `keyring`、`rusqlite`、`reqwest` 在 Rust 扩展里补上，都是本仓库已有的技术。
- **类型共享**：后端 DTO 已通过 ts-rs 生成 TypeScript 类型，TSX 界面可直接使用。
- **正文渲染**：阅读器的核心是渲染清洗后的 HTML，NSH 不需要为此再维护一套 webview 渲染栈。
- **维护风险**：MyGo 实质是单人项目；作者在 2026-10-08 关闭 iOS 的 PR #157 时表示不想维护移动端，一个多月后才自行重做。

MyGo 的优势是开箱能力更全。如果只做桌面端并且想少写胶水代码，它更省事。

备选：若 spike 结果不理想，可以用 Tauri 2 复用现有 Svelte SPA（约 6000 行），成熟度明显更高，代价是界面仍是 webview。

## 4. monorepo 布局

- 根目录改为 Cargo workspace：服务端为一个成员，新增一个共享 DTO 的小 crate，客户端放 `clients/app/`。
- 客户端 CI 使用独立 workflow 并按路径过滤，不进入 `ci-ok`，不影响服务端的检查与预算。
- iOS 构建需要 macOS runner 与 Xcode；Android 用 Linux runner 加 NDK。
- 客户端单独打标签（例如 `app-vX.Y.Z`），避免与服务端的版本一致性检查互相牵制。

## 5. 分阶段与工作量

| 阶段 | 内容 | 量级 |
|---|---|---|
| A. 设备令牌 | §2 全部内容，含测试与设计文档更新 | 几天 |
| B. Spike | 登录、列表、正文、标记已读；在 Windows 与 Android 上各跑一遍 | 约两周 |
| C. 在线版 MVP | 订阅管理、设置、主题、i18n、五平台打包 | 数周 |
| D. 离线阅读 | 本地库、增量同步、冲突处理；可能需要后端新增增量接口 | 最大的一块，放最后 |
| E. 上架 | Apple 开发者账号、签名、公证、商店审核 | 持续成本 |

Spike 的通过标准：NSH 的 Rust 扩展里 `rusqlite` + `reqwest`（自定义 CA）+ `keyring` 三者在 Windows 与 Android 上可用；`TextView` 渲染真实订阅正文时表格、代码块、图片无明显缺陷。

## 6. 开工前待定

1. 是否有 Mac。没有的话 iOS 只能依赖 CI 的 macOS runner 调试，第一版建议只做桌面与 Android。
2. 第一版是否需要离线阅读。建议不需要，先做纯在线客户端。
3. 设备令牌是否先于客户端单独发布（它对脚本和自动化也有用）。

## 7. 风险

- 两个框架都处在 0.x 高频迭代期，必须锁定精确版本并预留迁移成本。
- 自托管实例常见明文 HTTP 与自签名证书：iOS ATS 默认拦截明文，Android 需要显式放行，NSH 没有自定义 CA 接口。
- NSH 没有后台拉取接口，第一版只能在前台刷新。
- 上架与签名是持续成本，与代码量无关。

## 8. 来源

- <https://github.com/egoist/mygo>，<https://github.com/egoist/mygo/pull/157>，<https://github.com/egoist/mygo/releases>
- <https://github.com/longbridge/nsh>，<https://nsh.dev/llms.txt>，<https://nsh.dev/docs/compatibility>，<https://nsh.dev/docs/performance-report>
- <https://nsh.dev/elements/text-view>，<https://nsh.dev/elements/web-view>，<https://nsh.dev/docs/nshm>
