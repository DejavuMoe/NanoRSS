**NanoRSS 技术调研：GitHub 类 Feed、多 Token 与 SOCKS5 代理**

> 调研日期：2026-11-30。优先采用 GitHub 官方文档、GitHub 源码和 reqwest 源码；无法直接验证的内容均标注“未核实”。本文不是法律意见。

**结论摘要**

1. `releases.atom`、`tags.atom`、`commits/<branch>.atom` 可以作为轻量通知入口，但它们是 GitHub 网页/CDN 资源，不是有稳定分页合同的正式 API，只返回最近窗口，不能可靠回填历史。
2. `releases.atom` 在本次观察中确实包含完整 release note HTML，但这不是官方保证；完整 release 内容、资产、预发布/草稿状态应使用 REST Releases API。
3. Issue、PR、Discussions、Star 增量没有对应 Atom；Issue/PR 用 REST，Discussions 用 GraphQL，Star 建议用计数或 GraphQL 按 starredAt 查询。
4. 未认证 REST 限额是 **60 次/小时/IP**；认证后是 **5,000 次/小时/用户**。关键点是：**同一用户的所有 PAT、OAuth App、GitHub App 代请求共享这一个用户额度，不按 token 叠加**。
5. GraphQL 是 **5,000 points/小时/用户**，与 REST 主额度分开计算；单次查询至少 1 point，不能请求超过 500,000 个节点。
6. 认证条件请求返回 `304 Not Modified` 时，不计入 REST 主限额，但文档没有承诺不计二级限额；`GET /rate_limit` 不计主限额，但可能计二级限额。
7. **同一用户配置多个 token 不会增加 5,000/h 配额。** GitHub ToS 明确写着：“You may not share API tokens to exceed GitHub’s rate limitations.” 多 token 只能做失效轮换、过期替换和可用性冗余，不能做配额池。
8. 最小权限方案是 fine-grained PAT：资源所有者选个人账户，Repository access 选 `Public repositories (read-only)`，不额外授予 repository/org 权限；`Metadata: read` 通常是自动包含的最小元数据权限。先用 `GET /user` 验证 token 和身份。
9. Go 的 `net/http.Transport` 支持 `http`、`https`、`socks5`、`socks5h`，其中 `socks5` 与 `socks5h` 等价并采用远程 DNS；reqwest 0.13.x 的 `socks5` 是本地 DNS，`socks5h` 才是代理端 DNS。
10. 推荐“全局默认代理 + 按 Feed 覆盖”，不做按分类代理，不做静默直连回退，不做代理/IP 轮换规避限额；GitHub 的 Atom 和 API 应走同一条稳定出口。

**详细分析**

**1. GitHub 公开 Atom 源的能力与边界**

常用地址如下：

| 地址 | 内容 | 主要限制 | 建议用途 |
|---|---|---|---|
| `https://github.com/{owner}/{repo}/releases.atom` | Release 相关条目 | 最近窗口；无正式分页；可能混入 tag；无资产/草稿/预发布结构化字段 | 新 release 的轻量通知 |
| `https://github.com/{owner}/{repo}/tags.atom` | 最近 tag | 无 tag SHA、tarball、commit 元数据；窗口有限 | 可选的 tag 通知 |
| `https://github.com/{owner}/{repo}/commits/{branch}.atom` | 分支最近提交 | 无分页；无完整 diff；窗口有限 | 提交通知；REST 回填 |
| `https://github.com/{owner}/{repo}/commits.atom` | 默认分支提交 | 依赖默认分支；分支变化可能改变语义 | 可用，但建议显式写分支 |
| `https://github.com/{username}.atom` | 用户公开活动 | 条目窗口和稳定性无正式 API 合同；私有版本使用 token URL | 只做辅助；正式场景用 Events API |
| `https://github.com/{username}.private.atom?token=...` | 私有活动 | URL 内含旧式、不可单独撤销的 token | **不要存储、不要代理、不要展示** |

本次在 2026-11-30 直接打开 `https://github.com/cli/cli/releases.atom`，可以解析为 Atom；feed 标题是 `Release notes from cli`，首条是 `GitHub CLI 2.106.0`，`content type="html"` 中包含完整 release notes HTML。该观察说明“Atom 可能直接给出完整正文”，但不构成稳定性保证：[releases.atom 实例](https://github.com/cli/cli/releases.atom)。

社区实现和 2026-11 的一个 issue 把 `releases.atom` 当作“约 10 条最新 release/tag”的窗口使用；本次没有独立统计精确条数，因此应视为观察值，不是官方合同：[相关 issue](https://github.com/pingdotgg/t3code/issues/35457)。

几个容易踩的坑：

- **`releases.atom` 不一定是“真正的 Releases 列表”。** 2026 年社区报告 `dotnet/fsharp/releases.atom` 与 `tags.atom` 条目高度一致，甚至包含没有发布为 Release 的 tag；这说明不能把 Atom 当作 release 状态的权威来源：[社区讨论](https://github.com/orgs/community/discussions/204796)、[另一个历史讨论](https://github.com/orgs/community/discussions/157306)。
- **Atom 没有分页/游标。** 如果两次轮询之间新增的条目超过窗口，就会永久漏掉中间项。初次订阅必须用 REST 回填。
- **Atom 没有结构化 release 元数据。** 资产、下载数、`draft`、`prerelease`、release ID、作者、目标 commit 等应走 REST。
- **Commit Atom 不是完整 commit API。** 社区观察通常只有提交说明和变更文件列表，不含完整 diff；按作者、路径、时间范围过滤也要用 REST。
- **私有 feed 的 token 在 URL 查询参数里。** GitHub 文档明确说：私有 feed 只能通过 Basic Auth 获取，因为当前 feed URI 使用“older, non revocable auth tokens”：[REST feeds 文档](https://docs.github.com/en/rest/activity/feeds?apiVersion=2022-11-28)。这类 URL 很容易进入数据库、日志、代理日志、浏览器历史和 Referer，且不能像普通 PAT 一样单独撤销。NanoRSS 应直接禁止保存 tokenized private feed URL，私有仓库一律走带 `Authorization` header 的 REST。
- **Atom 的缓存行为没有官方合同。** GitHub 网页和 CDN 可能缓存，社区也报告过 release 页面/feed 更新延迟。实现上应保存 `ETag` 和 `Last-Modified` 并做条件 GET，但不能假设一定存在，也不能把 Atom 当成可精确计费的 REST 端点。
- **仓库级 Atom 没有正式 API 文档化。** GitHub docs 仓库仍有请求补充 Atom 文档的 issue，说明它更像“长期存在的网页功能”，不是稳定 API 合同：[github/docs#38439](https://github.com/github/docs/issues/38439)。

**2. Atom 还是 REST/GraphQL**

| 需求 | 首选 | 原因 |
|---|---|---|
| 最新 release 通知 | Atom | 轻量，通常可直接拿到正文 |
| 完整 release 列表、资产、草稿/预发布 | REST `/repos/{owner}/{repo}/releases` | 结构化字段、分页、稳定 ID |
| 历史 release/tag/commit 回填 | REST | Atom 没有分页和游标 |
| Tag 的结构化信息 | REST `/repos/{owner}/{repo}/tags` | 含 tag 指向的 commit SHA |
| Commit 的完整信息、diff、作者/路径/时间过滤 | REST `/repos/{owner}/{repo}/commits` | Atom 不含完整 diff，也不支持复杂过滤 |
| Issue | REST `/repos/{owner}/{repo}/issues` | Atom 没有 Issue feed；注意结果会混入 PR |
| Pull Request | REST `/repos/{owner}/{repo}/pulls` | Atom 没有 PR feed；按 `updated_at` 做增量 |
| Discussions | GraphQL | 目前主要走 GraphQL 的 repository discussions 连接 |
| Star 总数/净增量 | REST 的 `stargazers_count` | 最便宜；适合做计数快照 |
| 精确 star 增量/新 star 用户 | GraphQL `stargazers(orderBy: ...)` | 可按 starredAt 排序，但成本更高 |
| 用户公开活动 | REST Events API | 有正式限制说明；Atom 只适合辅助 |

REST 参考：[Releases](https://docs.github.com/en/rest/releases/releases)、[Commits](https://docs.github.com/en/rest/commits/commits)、[Issues](https://docs.github.com/en/rest/issues/issues)、[Pulls](https://docs.github.com/en/rest/pulls/pulls)、[Starring](https://docs.github.com/en/rest/activity/starring)、[Discussions GraphQL](https://docs.github.com/en/graphql/guides/using-the-graphql-api-for-discussions)。

Events API 的硬限制要特别注意：

- 最多约 300 个事件；
- 超过 30 天的事件不返回，即使总数少于 300；
- 延迟可能从 30 秒到 6 小时；
- 响应支持 `ETag` 和 `X-Poll-Interval`，应按 `X-Poll-Interval` 轮询：[REST Events](https://docs.github.com/en/rest/activity/events)。

所以“用户活动”不能承诺实时。Star 方面，公开 Events 里可能出现 WatchEvent，但受 300/30 天/延迟限制，不适合作为精确增量来源。更稳的做法是：REST 取 `stargazers_count` 做净变化；需要用户级增量时再用 GraphQL stargazers 分页，并接受 unstar 造成的净变化不等于“新增人数”。

**3. 认证与限流：最容易理解错的部分**

官方定义：

| 场景 | 限额 |
|---|---|
| 未认证 REST | **60 次/小时，按来源 IP** |
| 认证 REST | **5,000 次/小时，按 GitHub 用户** |
| GraphQL | **5,000 points/小时，按 GitHub 用户** |
| 单次 GraphQL 查询 | 至少 1 point；不能超过 500,000 个节点 |
| GraphQL 连接参数 | `first`/`last` 必须在 1–100 |

REST 官方原文：

> “All of these requests count towards your personal rate limit of 5,000 requests per hour.”

并且 OAuth App、GitHub App 代表用户发出的请求，也会和该用户的 PAT 共用这个额度。GitHub App 可能有更高的 15,000/h 额度，但高额度 App 的请求会消耗用户较低额度的预算。参考：[REST rate limits](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api)。

GraphQL 的计费不是“请求数”而是 points：按每个 connection 需要的请求数累加，再除以 100 并四舍五入，最低 1 point。单次查询最多 500,000 个节点；`first`/`last` 上限 100。超时还可能额外扣点。参考：[GraphQL rate limits](https://docs.github.com/en/graphql/overview/rate-limits-and-query-limits-for-the-graphql-api)。

二级限流是另一层，且不能直接查询状态：

- 并发请求不超过 **100**，REST 和 GraphQL 共享；
- REST 约 **900 points/分钟**；
- GraphQL 约 **2,000 points/分钟**；
- 约 **90 秒 CPU 时间/60 秒真实时间**，其中 GraphQL 最多 60 秒；
- 内容创建类请求约 **80/分钟、500/小时**；
- 二级限额可能因未公开原因触发，且参数会变化。

遇到限流的正确处理：

- 有 `Retry-After`：至少等到该时间；
- `x-ratelimit-remaining: 0`：等到 `x-ratelimit-reset`；
- 否则：至少等 60 秒，再做指数退避；
- 继续硬重试可能导致集成被 ban。

文档原文还包括：“Continuing to make requests while you are rate limited may result in the banning of your integration.”

**条件请求 304：**

官方原文：

> “Making a conditional request does not count against your primary rate limit if a `304` response is returned and the request was made while correctly authorized with an `Authorization` header.”

也就是说：

- 只有正确带 `Authorization` 的 REST 条件请求，304 才免主限额；
- 未认证请求不享受这个规则；
- 文档没有说 304 免二级限额，保守设计应假设它仍可能计入每分钟/CPU/并发类限制；
- `GET /rate_limit` 不计主限额，但可能计二级限额，不能无脑高频轮询；
- `x-ratelimit-*` 响应头才是权威，且因为 GitHub 多区域处理，剩余值可能波动；不要依赖精确的剩余数字做硬判断。

参考：[REST best practices](https://docs.github.com/en/rest/using-the-rest-api/best-practices-for-using-the-rest-api)、[Rate limit endpoint](https://docs.github.com/en/rest/rate-limit/rate-limit)。

**4. 最小权限 PAT：公开仓库场景**

推荐配置：

1. GitHub → Settings → Developer settings → Personal access tokens → **Fine-grained tokens** → Generate new token。
2. Resource owner 选**个人账户**；如果目标是组织私有仓库，才选组织。
3. Repository access 选 **`Public repositories (read-only)`**。
4. 不额外勾选 repository/org permissions。fine-grained token 通常会自带最小的 `Metadata: read`；这是只读元数据权限，不是额外的写权限。
5. 对私有仓库才改成 `Only select repositories`，并只给需要的 `Contents: read`；Issue/PR/Discussions 再按端点补 `Issues: read`、`Pull requests: read` 等。
6. Expiration 建议 90–180 天；最长可设 1 年，也可设不过期，但不建议。
7. 生成后只显示一次，立即加密存储。
8. 用 `GET /user` 验证 token 是否有效并取得登录名；该端点对 fine-grained token **不要求任何权限**：[Users API](https://docs.github.com/en/rest/users/users)。
9. 用一次 `GET /rate_limit` 建立初始额度快照；之后优先从普通请求响应头更新，不要频繁单独查询。

GitHub 文档明确说 fine-grained token “always include read-only access to all public repositories”：[Managing PATs](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/managing-your-personal-access-tokens)。

额外的安全事实：

- fine-grained PAT 最多 **50 个**；
- 有效期最长 1 年或不过期；
- 一年未使用会自动撤销；
- 被推送到公开 repo/gist 的 token 会被自动撤销；
- classic PAT 即使**不加任何 scope**，也只应访问公开信息，但 classic token 的权限模型更粗、通常更长寿命，安全性不如 fine-grained。

参考：[Credential types](https://docs.github.com/en/organizations/managing-programmatic-access-to-your-organization/github-credential-types)、[Token expiration](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/token-expiration-and-revocation)。

**关键判断：** 对 NanoRSS 这种单用户、主要抓公开仓库的场景，**一个** fine-grained PAT 通常就够了。公开仓库的 Releases/Commits/Tags 端点可以在没有额外 permission 的情况下读取公开资源；token 的作用主要是把 60/h 提升到 5,000/h，并让请求可识别、可审计。具体到某个端点是否对 fine-grained token 有额外 permission 要求，应以该端点文档和实际 403 响应为准；建议上线前做一次集成测试。

**5. “多 Token 池”：技术上无效，合规上危险**

先把结论说透：

- **同一 GitHub 用户的多个 PAT 不产生多个 5,000/h 额度。** 它们共享用户级配额。
- 按每个 token 的 `X-RateLimit-Remaining` 做“池调度”没有意义，因为同一身份下这些数字本质上是同一个桶。
- 真正有独立额度的是不同 GitHub 身份，但：
  - GitHub ToS H 节明确禁止：“You may not share API tokens to exceed GitHub’s rate limitations.”
  - ToS B.3 还规定：“One person or legal entity may maintain no more than one free Account.”
  - ToS 还写明滥用或过度频繁请求可能导致 API 访问被临时或永久停用。

ToS 原文：[GitHub Terms of Service](https://docs.github.com/en/site-policy/github-terms/github-terms-of-service)。

因此：

| 做法 | 判断 |
|---|---|
| 同一用户配置主/备 token，失效时切换 | 合理，属于可用性/轮换 |
| 同一用户多 token 按剩余额度分配请求 | 技术无收益；不应作为“扩容”功能 |
| 不同用户 token 自动聚合成全局池 | 高风险，可能违反 token sharing 条款；且涉及他人凭据/同意问题 |
| 创建多个免费账号增加额度 | 明确违反“一人一个免费账号”条款 |
| 轮换代理/IP 让未认证请求绕过 60/h | 属于规避限额，不建议，风险高 |
| 用 GitHub App 的高额度请求替用户刷量 | 也会消耗用户较低额度；不能当成绕过手段 |

产品上应把“多 Token”改名为：

- **GitHub 身份（identity）**：一个 GitHub 登录身份；
- **凭据（credential）**：该身份下的主 token/备用 token；
- UI 明确显示：“这些凭据共享同一 5,000/h 配额，不会叠加。”

如果用户确实配置了两个不同身份，系统也应要求显式指定哪个 Feed 用哪个身份，**不能自动把另一个身份当作“额度更大的池”**。这既避免合规风险，也避免用户误以为吞吐会翻倍。

**6. 把 GitHub 仓库做成特殊源类型**

建议把“GitHub repo”设计成一个**仓库包（repository bundle）**，而不是三个互不相关的 RSS URL。

添加流程：

```text
用户输入 owner/repo
  -> GET /repos/{owner}/{repo}
  -> 保存 repo id、default_branch、visibility、has_issues、has_discussions
  -> 创建 3 个 GitHub 子源：releases、commits、tags
  -> 用户选择分类、公开状态、代理、轮询间隔
  -> 初次同步用 REST 回填最近数据
  -> 后续优先 Atom + 条件 GET，失败时 REST 回退
```

默认策略建议：

- `releases`：默认启用；
- `commits`：默认启用，跟踪默认分支；
- `tags`：生成但默认关闭。原因是 `releases.atom` 和 `tags.atom` 经常高度重复，默认开启会让用户看到双份内容；
- `issues`、`pulls`、`discussions`、`stars`：按需开启，不默认创建；
- 每个子源单独设置分类、公开开关、代理和轮询间隔；
- 仓库改名时用 `github_repo_id` 识别，REST 返回 301 时更新 owner/repo；不要用字符串作为唯一身份；
- 默认分支变化时，如果子源是“跟踪默认分支”模式就自动更新；如果用户固定了分支，就不要悄悄改。

推荐的子源类型：

| `kind` | 传输方式 | 说明 |
|---|---|---|
| `releases` | Atom 优先，REST 回填/回退 | 通知快，结构化数据靠 REST |
| `tags` | Atom 可选，REST 回填 | 默认关闭，避免与 releases 重复 |
| `commits` | Atom 优先，REST 回填/回退 | 必须显式记录分支 |
| `issues` | REST | 过滤掉 `pull_request` 字段非空的条目 |
| `pulls` | REST | 按 `updated_at` 做增量 |
| `discussions` | GraphQL | 目前没有等价 Atom |
| `stars` | REST 计数/GraphQL 列表 | 建议做净值快照，不承诺精确新增人数 |
| `user_events` | REST Events | 遵守 300/30 天/延迟限制 |

公开展示的产品规则：

- `public_enabled` 存在**每个 feed**上，不从分类隐式继承；
- 分类上的“公开”按钮只是一次批量更新，底层仍然逐 feed 写入；
- 私有仓库的 feed 永远不能公开；
- 仓库从 public 变成 private 时，下次同步应自动关闭公开并清理公开页面，不能继续暴露已抓取的旧内容；
- 公开 HTML 必须做白名单 sanitize；Release 正文里的图片、链接、脚本和外部追踪资源都要处理。

**7. SOCKS5 与 HTTP(S) 代理实现**

**Go**

`net/http.Transport` 的 `Proxy` 字段支持：

- `http`
- `https`
- `socks5`
- `socks5h`

官方源码注释明确写着：

> `"socks5" is treated the same as "socks5h"`

并且 Go 的 SOCKS5 实现会在目标不是 IP 时发送 FQDN，让代理解析域名，而不是本地先解析。参考：[net/http Transport](https://pkg.go.dev/net/http#Transport)、[transport.go](https://github.com/golang/go/blob/master/src/net/http/transport.go)、[socks_bundle.go](https://github.com/golang/go/blob/master/src/net/http/socks_bundle.go)。

实现建议：

- 优先使用 `golang.org/x/net/proxy.SOCKS5` 配置 `proxy.Auth{User, Password}`，再把它包装成 `DialContext` 挂到 `http.Transport`；这样 SOCKS5 用户名/密码认证最明确，支持 RFC 1928/1929。
- `http.Transport` 的 URL userinfo 也能表达代理凭据，但其文档措辞主要围绕 `Proxy-Authorization`，不要把它当作 SOCKS5 认证的唯一依据；需要认证时用 `x/net/proxy` 更稳。
- 每个代理配置复用一个 `Transport`/`http.Client`，不要每个请求新建；否则连接池和 HTTP/2 都会失效。
- 设置连接超时、TLS 握手超时、响应头超时和总超时；建议连接 10 秒、TLS 10 秒、总请求 30 秒起步。
- 对 GitHub 只使用 `https://api.github.com` 和 `https://github.com`，不要让 token 走明文 HTTP。

示意（不是项目实现）：

```go
d, _ := proxy.SOCKS5("tcp", "proxy:1080",
    &proxy.Auth{User: "u", Password: "p"},
    &net.Dialer{Timeout: 10 * time.Second})

tr := &http.Transport{
    DialContext: func(ctx context.Context, network, addr string) (net.Conn, error) {
        return d.(proxy.ContextDialer).DialContext(ctx, network, addr)
    },
    ForceAttemptHTTP2:   true,
    TLSHandshakeTimeout: 10 * time.Second,
}
```

HTTP(S) 代理则可以直接：

```go
u, _ := url.Parse("http://user:pass@proxy:8080")
tr.Proxy = http.ProxyURL(u)
```

**Rust / reqwest**

reqwest 需要启用 `socks` feature。0.13.5 的源码明确区分：

- `socks4` / `socks5`：**本地 DNS**
- `socks4a` / `socks5h`：**代理端 DNS**

参考：[reqwest](https://docs.rs/reqwest/latest/reqwest/)、[Proxy](https://docs.rs/reqwest/latest/reqwest/struct.Proxy.html)、[connect.rs 源码](https://docs.rs/reqwest/latest/src/reqwest/connect.rs.html)。

因此 Rust 版本应优先写 `socks5h://`，而不是 `socks5://`：

```rust
let client = reqwest::Client::builder()
    .proxy(reqwest::Proxy::all("socks5h://user:pass@proxy:1080")?)
    .build()?;
```

风险点：

- 使用 `socks5://` 时，reqwest 可能先在本地解析域名，DNS 查询会泄漏到本机网络；
- 代理认证信息放在 URL 中时，务必避免把完整 URL 写进日志；
- 如果代理使用自签 TLS 证书，正确做法是配置受信 CA，不要关闭证书校验；
- 每个代理配置建一个 `Client`，复用连接池。

**全局 vs 按源 vs 按分类**

| 方案 | 评价 |
|---|---|
| 全局默认代理 | MVP 必做，简单、行为可预测 |
| 按 Feed 覆盖 | 推荐；例如 GitHub 走代理，本地 RSS 直连 |
| 按分类代理 | 不推荐做进 MVP；继承关系容易让用户误判，也会增加“到底走了哪条路”的排障成本 |
| 代理组 + 失败回退 | 可作为 Phase 2；只在显式配置的组内回退 |

代理组的关键规则：

- 代理失败时只在组内切换到下一个健康代理；
- **默认不静默回退到直连**，否则会泄漏流量，违背用户选择代理的隐私/网络意图；
- 如果要直连，必须由用户显式开启 `allow_direct`；
- 不要用代理轮换来增加未认证 GitHub 配额或规避限流；
- GitHub 的 `github.com` 和 `api.github.com` 建议走同一条稳定出口，避免请求来源频繁变化和难以排障。

**健康检查**

建议不要每次请求都探测代理，而是：

- 启动时、代理配置变更时、连续失败后检查；
- 通过代理拨号 `github.com:443` 并完成 TLS 握手；HTTP 代理可以用 CONNECT；
- 检查结果缓存 1–5 分钟；
- 连续 3 次失败进入 unhealthy，指数冷却（1 分钟、5 分钟、15 分钟，上限 1 小时）；
- 只做一次探测，成功即恢复；
- 不要把外部 IP 回显服务作为健康检查依赖；
- 区分 `407 Proxy Authentication Required`、SOCKS5 认证失败、DNS 失败、TLS 证书失败和 GitHub 5xx；
- 代理密码、token、私有 feed URL 全部从日志中脱敏。

**8. 数据模型草案**

下面用 SQL-ish 形式表达，不是项目代码：

```text
github_identities(
  id, login, github_user_id, created_at
)

github_credentials(
  id, identity_id, label, kind,
  secret_ciphertext, secret_nonce, key_version,
  fingerprint, expires_at, state,
  last_validated_at, last_used_at, invalid_reason
)

rate_limit_windows(
  identity_id, resource,          -- rest / graphql
  limit_value, remaining, used,
  reset_at, secondary_cooldown_until,
  observed_at,
  PRIMARY KEY(identity_id, resource)
)

proxies(
  id, name, scheme,               -- http / https / socks5 / socks5h
  host, port, username,
  password_ciphertext, password_nonce,
  enabled, health_state,
  last_checked_at, cooldown_until,
  last_error_sanitized
)

proxy_groups(
  id, name, mode                  -- failover / first_healthy
)

proxy_group_members(
  group_id, proxy_id, priority
)

feed_categories(
  id, parent_id, name
)

feeds(
  id, kind, title, category_id,
  proxy_id, proxy_group_id,
  identity_id,
  enabled, public_enabled, public_slug,
  poll_interval_sec, next_fetch_at,
  etag, last_modified,
  failure_count, last_success_at,
  last_error,
  created_at, updated_at
)

github_repositories(
  id, owner, repo, github_repo_id,
  default_branch, visibility,
  default_identity_id,
  created_at, last_checked_at,
  UNIQUE(owner_key, repo_key)
)

github_sources(
  id, feed_id UNIQUE, repo_id,
  kind,                           -- releases/tags/commits/issues/pulls/discussions/stars/user_events
  branch, branch_mode,            -- default / pinned
  query_json,
  transport,                      -- atom / rest / graphql
  cursor_json,
  created_at
)

feed_items(
  id, feed_id, external_id, url,
  title, author, published_at, updated_at,
  content_html, content_hash, fetched_at,
  UNIQUE(feed_id, external_id)
)
```

关系解释：

- 一个 GitHub 身份有多个凭据；
- 额度状态按身份保存，不按 token 保存；
- 一个 GitHub 仓库有多个子源；
- 每个子源对应一个 feed；
- feed 可挂分类、代理或代理组；
- 分类只是文件夹，公开状态不继承；
- `proxy_id` 和 `proxy_group_id` 互斥；
- 私有仓库的 feed 必须在应用层强制 `public_enabled = false`。

**9. 调度伪代码**

```text
fetch(feed):
  identity = feed.identity_id or default_identity()
  now = clock.now()

  if feed.uses_api:
      quota = rate_limit_windows[identity][resource_for(feed)]

      if quota.secondary_cooldown_until > now:
          defer(feed, quota.secondary_cooldown_until + jitter())
          return

      if quota.remaining <= reserve(quota.limit) and now < quota.reset_at:
          defer(feed, quota.reset_at + jitter())
          return

  credential = first_healthy_credential(identity)
  if not credential:
      pause_identity_sources(identity, "no valid credential")
      return

  proxy = resolve_proxy(feed)   # feed override > global; group only if configured
  client = cached_client_for(proxy)

  request = build_request(
      feed, credential, proxy,
      etag=feed.etag, last_modified=feed.last_modified
  )

  response = client.send(request)

  if response.status == 304:
      touch_success(feed)
      schedule_normal(feed)
      return

  if response.status == 200:
      if response.is_graphql and response.errors indicates rate limit:
          handle_rate_limit(identity, response)
          return

      parse_and_upsert_items(feed, response)   # idempotent by external_id
      update_validators(feed, response)
      if feed.uses_api:
          update_rate_headers(identity, response)
      schedule_normal(feed)
      return

  if response.status == 401:
      mark_credential_invalid(credential)
      next = next_credential_same_identity(identity)
      if next:
          retry_once_same_identity()
      else:
          pause_identity_sources(identity, "credentials expired/revoked")
      return

  if response.status in (403, 429):
      if response.headers.retry_after:
          cooldown_identity(identity, retry_after)
      else if response.headers.x_ratelimit_remaining == "0":
          cooldown_identity(identity, x_ratelimit_reset)
      else if response.is_secondary_limit:
          cooldown_identity(identity, max(60s, backoff()))
      else:
          surface_permission_or_sso_error(feed, response)
      return

  if response.status >= 500:
      backoff_feed(feed)
      if network_error_via_proxy:
          mark_proxy_unhealthy(proxy)
          failover_within_proxy_group_only(feed)
      return

  if response.status == 404:
      repeated_404(feed) ? disable_and_alert(feed) : backoff_feed(feed)
```

调度规则：

- 每个 GitHub 身份默认只允许 **1 个 in-flight API 请求**；
- 全局并发建议 2–4，远低于 GitHub 的 100；
- 为手动刷新预留约 10–20% 额度，但这只是启发式，不能替代 403/429 处理；
- 所有计划加 10–20% 抖动，避免整点同步；
- 同一身份额度耗尽时，**不要切换到另一个身份**来“补额度”；
- 同一身份 token 失效时，才切换到同身份的备用凭据；
- `403` 权限错误不要冷却整个身份，要显示权限/SSO 问题；
- `401` 不要无限重试；
- `404` 连续出现时按仓库被删/改名/无权限处理，而不是每次轮询都请求；
- GraphQL 可能返回 HTTP 200 但 `errors` 表示限流，必须检查 body；
- Atom 请求也保存 `ETag`/`Last-Modified`，但不要把 Atom 的 304 当作 REST API 的主限额豁免来建模。

建议轮询间隔：

| 源 | 基础间隔 |
|---|---|
| Releases | 30–60 分钟 |
| Tags | 30–60 分钟，默认关闭 |
| Commits（活跃仓库） | 10–30 分钟 |
| Commits（空闲仓库） | 60 分钟 |
| Issues / PRs | 15 分钟 |
| Discussions | 30–60 分钟 |
| Stars 计数 | 6–24 小时 |
| 用户公开活动 | 15–30 分钟，并遵守 `X-Poll-Interval` |

初次回填要设上限，例如 Releases 30 条、Tags 100 条、Commits 100 条、Issues/PRs 100 条。不要一上来抓完整历史。

**对 NanoRSS 的具体建议**

**P0：MVP 必须做**

- 增加“GitHub 仓库”源类型；输入 owner/repo 后校验仓库并生成 releases/commits/tags 子源。
- `releases` 和 `commits` 默认启用，`tags` 默认关闭，避免重复。
- Atom 作为通知快路径；REST 作为初次回填、结构化数据和失败回退。
- 一个 GitHub 身份默认一个 fine-grained PAT；支持同身份主/备凭据，但 UI 明确“不增加额度”。
- 额度状态按身份保存；不要做“按 token 剩余额度分配”的池。
- 全局默认代理 + 按 Feed 覆盖；支持 `http`、`https`、`socks5`、`socks5h`。
- GitHub 的 `github.com` 和 `api.github.com` 走同一代理出口；代理失败默认不直连。
- 私有 feed URL 永不入库；私有仓库只用 REST + Authorization header。
- 公开展示使用逐 Feed 白名单；私有仓库自动禁止公开。
- 所有 token、代理密码加密存储；日志脱敏；公开 HTML 做 sanitize。

**P1：稳定后再做**

- Issues/PR 子源；注意 Issues 接口会混入 PR。
- Discussions 子源，走 GraphQL，限制查询节点数。
- Star 计数快照；需要用户级增量时再加 GraphQL stargazers。
- 代理组和组内 failover；健康检查、冷却、半开探测。
- Token 过期提醒、最近验证时间、失效原因和“一键替换”流程。
- 分类级“批量公开/取消公开”操作，但底层仍逐 Feed 写入。

**P2：不要急着做**

- 按分类代理。继承关系会让“这条 Feed 到底走了哪条代理”变得不透明。
- 多身份自动聚合额度。这是合规和产品叙事的双重陷阱。
- 代理/IP 轮换。不要把“绕限流”做成功能。
- 用 GitHub App 替代 PAT 的复杂接入。单用户阶段不需要；未来多租户再考虑 GitHub App/OAuth。

建议的 UI 文案：

- “GitHub 身份：@alice”
- “该身份下所有凭据共享 5,000 次/小时 REST 配额，不会叠加”
- “当前身份剩余：4,820 / 5,000（上次观测）”
- “凭据：主 / 备用；备用仅用于失效轮换”
- “代理：继承全局 / 直连 / 指定代理”
- “公开：仅此子源；分类批量操作”
- “Tags 默认关闭，因为经常与 Releases 重复”

**风险与待决问题**

| 风险/问题 | 影响 | 处理建议 |
|---|---|---|
| 仓库级 Atom 不是正式稳定 API | URL、字段、窗口、缓存行为可能变化 | 视为 best-effort；REST 始终可回退；做多仓库兼容测试 |
| `releases.atom` 可能混入 tag/非真正 release | 用户看到错误 release 或重复条目 | 用 REST 校验 release ID、draft、prerelease |
| Atom 窗口无分页 | 轮询间隔过长会漏条目 | 初次 REST 回填；限制轮询间隔；记录 gap |
| `releases.atom` 完整正文只是观察 | 某天可能只剩摘要 | REST `body` 作为权威；Atom 仅展示缓存 |
| 304 是否计二级限额未明确 | 高频条件请求仍可能被限 | 保守限速；不要因 304 无限缩短轮询 |
| 同用户多 token 被误当配额池 | 功能无效，且有 ToS 风险 | 按身份建额度；UI 明确共享；不做自动跨身份补额度 |
| 多免费 GitHub 账号 | 明确违反 ToS B.3 | 不提供“多账号扩容”引导 |
| 私有 feed token 不可撤销/易泄漏 | 活动隐私泄露 | 禁止保存 tokenized URL；只用 REST header |
| Fine-grained PAT 的“零额外权限”UI 行为 | 不同时间/账户可能略有差异 | 用 `GET /user` 和实际 release/commit 请求做验收；必要时保留 `Metadata: read` |
| 私有仓库权限不足 | 403，用户不知道为什么 | 显示所需 permission；区分 403 限流、SSO、权限不足 |
| 代理 DNS 泄漏 | 本地 DNS 暴露目标域名 | Rust 用 `socks5h`；Go 用 `socks5`/`socks5h` 并避免预解析 |
| 代理失败后静默直连 | 隐私/网络策略被绕过 | 默认 fail closed；直连必须显式允许 |
| 公开 Release HTML 含脚本/追踪图片 | XSS、隐私泄漏 | 白名单 sanitize；图片代理或剥离；CSP |
| 公开 feed 抓取了私有仓库 | 严重数据泄漏 | 发布前校验 `visibility`；仓库转私有自动下线 |
| 用户活动延迟 30 秒–6 小时 | 无法做实时提醒 | 产品文案明确“非实时”；不要承诺秒级 |
| Star 增量不是精确新增人数 | 统计口径误导 | 标明“净变化”；需要精确用户列表时用 GraphQL |
| 任意 Feed URL 的 SSRF | 可能访问内网 | 单用户风险较低；公开模式应限制 scheme/host/私有 IP |

**尚未核实的事项**

- `tags.atom` 和 `commits/<branch>.atom` 的精确条目数、响应头和 304 行为，本次环境未能直接抓取；
- Fine-grained PAT 创建页在 2026-11 的实际交互是否允许“完全不勾选任何 permission”；文档只明确 public read-only 和最小权限原则；
- 真实 SOCKS5 代理的 DNS、认证和失败回退未做端到端联调；
- GitHub ToS 对“不同合法身份之间如何调度”的解释需要法律/合规确认；
- GraphQL Discussions 的具体 fine-grained permission 和查询成本需要按实际 schema 做一次集成测试。

**参考资料**

- [REST rate limits](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api)
- [REST best practices / conditional requests](https://docs.github.com/en/rest/using-the-rest-api/best-practices-for-using-the-rest-api)
- [Rate limit endpoint](https://docs.github.com/en/rest/rate-limit/rate-limit)
- [GraphQL rate limits](https://docs.github.com/en/graphql/overview/rate-limits-and-query-limits-for-the-graphql-api)
- [GitHub Terms of Service](https://docs.github.com/en/site-policy/github-terms/github-terms-of-service)
- [Managing personal access tokens](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/managing-your-personal-access-tokens)
- [GitHub credential types](https://docs.github.com/en/organizations/managing-programmatic-access-to-your-organization/github-credential-types)
- [Token expiration and revocation](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/token-expiration-and-revocation)
- [REST feeds / private feed warning](https://docs.github.com/en/rest/activity/feeds?apiVersion=2022-11-28)
- [REST events](https://docs.github.com/en/rest/activity/events)
- [Users API](https://docs.github.com/en/rest/users/users)
- [Releases API](https://docs.github.com/en/rest/releases/releases)
- [Commits API](https://docs.github.com/en/rest/commits/commits)
- [Repositories/ tags API](https://docs.github.com/en/rest/repos/repos)
- [Issues API](https://docs.github.com/en/rest/issues/issues)
- [Pulls API](https://docs.github.com/en/rest/pulls/pulls)
- [Starring API](https://docs.github.com/en/rest/activity/starring)
- [Discussions GraphQL guide](https://docs.github.com/en/graphql/guides/using-the-graphql-api-for-discussions)
- [Forming GraphQL calls](https://docs.github.com/en/graphql/guides/forming-calls-with-graphql)
- [Go net/http Transport](https://pkg.go.dev/net/http#Transport)
- [Go transport source](https://github.com/golang/go/blob/master/src/net/http/transport.go)
- [Go SOCKS5 bundle](https://github.com/golang/go/blob/master/src/net/http/socks_bundle.go)
- [golang.org/x/net/proxy](https://pkg.go.dev/golang.org/x/net/proxy)
- [reqwest](https://docs.rs/reqwest/latest/reqwest/)
- [reqwest Proxy](https://docs.rs/reqwest/latest/reqwest/struct.Proxy.html)
- [reqwest connect.rs source](https://docs.rs/reqwest/latest/src/reqwest/connect.rs.html)
- [cli/cli releases.atom 实例](https://github.com/cli/cli/releases.atom)
- [社区：releases.atom 与 tags.atom 差异](https://github.com/orgs/community/discussions/204796)
- [社区：release/tag 混用历史讨论](https://github.com/orgs/community/discussions/157306)
- [github/docs#38439：Atom 文档缺口](https://github.com/github/docs/issues/38439)

未做/未核实：真实网络抓取 `tags.atom`/`commits` 的响应头、Fine-grained PAT 创建页点击验证、SOCKS5 端到端联调、法律意见。风险：Atom 窗口/缓存、304 的二级限额和 ToS 解释都可能在上线前带来偏差，需按报告中的验收项补测。