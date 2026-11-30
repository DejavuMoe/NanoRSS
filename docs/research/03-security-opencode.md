# NanoRSS 安全设计调研报告

> 调研时间：2026-11-30  
> 资料范围：优先采用官方文档、RFC、W3C、GitHub Security Advisory、项目 release/changelog 与源码说明。  
> 说明：NanoRSS 的具体技术栈尚未给出；下文涉及 Go 的实现细节按“若采用 Go，与 Miniflux 同栈”假设。SOCKS5 库的实际 ATYP 行为、SQLCipher 与具体 SQLite 驱动的兼容性，未核实到 NanoRSS 代码层面。

## 结论摘要

1. **RSS 阅读器最大的攻击面不是登录页，而是抓取器。** Feed URL、重定向、图标、全文抓取、图片代理、代理 URL 都可能是 SSRF 入口。
2. **SSRF 不能只靠 URL 黑名单。** 必须在“解析 URL、解析 DNS、实际连接、每一次重定向”四个点做校验，并用网络出口策略兜底。
3. **SOCKS5 是安全边界的分叉点。** `socks5://` 通常由客户端解析 DNS 并发送 IP，应用还能做 IP 级校验；`socks5h://` 把域名交给代理解析，应用层 IP 黑名单基本失效，必须由代理或防火墙做私网/metadata ACL。
4. **第三方 HTML 必须按“不可信 HTML”处理。** 用维护中的 allowlist sanitizer，不用正则；所有标题、作者、链接、属性等标量字段仍要上下文转义。
5. **CSP 是减损层，不是消毒层。** 使用响应头 CSP、nonce、`strict-dynamic`、`frame-ancestors 'none'`、`base-uri 'none'`；媒体代理路由使用 `default-src 'none'; sandbox`。
6. **XML 要默认关闭 DTD 和外部实体。** 即使解析器默认不解析外部实体，也要限制深度、节点数、token 大小、压缩后/解压后体积和总耗时。
7. **认证不要做客户端密码哈希挑战。** 浏览器把密码经 TLS 交给服务端，服务端用 Argon2id 校验；FreshRSS 2026 的 DES 降级认证绕过就是反例。
8. **SQLite 里的 GitHub Token、代理密码应做应用层 AEAD 字段加密。** KEK 放 Docker secret/文件，DEK 被 KEK 包裹后存库；数据库加密只能防离线窃取，防不了主机或容器已被攻陷。
9. **公开展示页要当成独立产品面。** 默认关闭、显式选择、独立投影、最好独立域名；绝不暴露 Feed URL、认证信息、未读状态、内部 ID。
10. **容器与供应链是“最后一道保险”。** 非 root、只读 rootfs、`cap_drop: ALL`、`no-new-privileges`、默认 seccomp；发布 SBOM、provenance、签名，并持续跑依赖漏洞检查。

---

## 1. 威胁模型与信任边界

### 1.1 资产

- 管理员密码哈希、Passkey 公钥、TOTP 种子、恢复码。
- 会话 cookie、CSRF token。
- GitHub Token、SOCKS5 代理密码、带认证的 Feed URL。
- 订阅列表、分类、已读/未读、收藏、笔记等隐私数据。
- 主机和内网可达性：localhost 服务、Docker 网络、LAN、云元数据。
- 公开展示页的发布内容与站点声誉。

### 1.2 攻击者

- **恶意 Feed 发布者**：控制 XML/HTML、图片 URL、重定向、`xml:base`、iframe、SVG、超长内容。
- **公网扫描者/暴力破解者**：如果 NanoRSS 暴露在互联网。
- **公开页访问者**：可能利用公开页 XSS、缓存、信息泄露或 DoS。
- **供应链攻击者**：依赖、基础镜像、GitHub Actions、构建产物。
- **被攻陷的代理或容器环境**：SOCKS5 代理、Docker 网络、云元数据。

### 1.3 单用户不等于低风险

单用户减少的是“横向越权/多租户隔离”问题，不减少以下风险：

- 恶意 Feed 内容仍然可以让服务器访问内网。
- 公开展示页会把原本私有的内容暴露给任意访问者。
- 浏览器 XSS 仍然可以接管管理员会话。
- 主机/容器被攻陷后，所有 Token 和数据库都可读。
- 供应链攻击与用户数量无关。

### 1.4 信任边界

| 边界 | 主要威胁 | 主要控制 |
|---|---|---|
| 浏览器 ↔ NanoRSS | XSS、CSRF、点击劫持、会话窃取 | sanitizer、CSP、cookie 属性、CSRF token、`frame-ancestors` |
| NanoRSS ↔ SQLite | 数据库/备份被窃取 | 字段级 AEAD、KEK 分离、备份加密 |
| NanoRSS ↔ 外网 | SSRF、云元数据、内网扫描 | 统一抓取器、IP 校验、网络出口 ACL |
| NanoRSS ↔ SOCKS5 | DNS 解析位置、代理被滥用 | 全局可信代理、代理侧 ACL、禁止 Feed 控制代理 |
| 管理站 ↔ 公开站 | 公开页 XSS 打到管理员、缓存串数据 | 独立投影、独立域名、独立 cookie 作用域 |
| 构建 ↔ 运行 | 恶意依赖/镜像 | 锁文件、SBOM、provenance、签名、最小权限 CI |

---

## 2. SSRF：重点不是“封几个 IP”，而是“连接时仍然可信”

### 2.1 典型入口

RSS 阅读器至少有这些出站请求：

- 用户填写的 Feed URL。
- Feed 的 HTTP 重定向目标。
- Feed 图标、封面、favicon。
- 条目内图片、音频、视频、enclosure。
- “抓取全文”目标页面。
- WebSub/推送回调、Webhook、通知集成。
- 用户配置的代理 URL（如果允许 per-feed proxy）。

其中 **Feed 内容里的 URL 是不可信的**，即使添加 Feed 的人是管理员。恶意 Feed 可以放一张 `http://169.254.169.254/latest/meta-data/` 的图片，也可以 302 到内网。

### 2.2 必须覆盖的地址类型

以下是“至少要考虑”的集合，不是永久完整清单：

| 类别 | 示例 | 说明 |
|---|---|---|
| 未指定/本机 | `0.0.0.0/8`, `127.0.0.0/8`, `::`, `::1` | Linux 上连接 `0.0.0.0` 可能落到本机服务 |
| 私有地址 | `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `fc00::/7` | RFC1918 / ULA |
| 链路本地/元数据 | `169.254.0.0/16`, `fe80::/10` | 包含 `169.254.169.254`、`169.254.170.2`、`169.254.170.23`、`fd00:ec2::254` |
| 共享地址 | `100.64.0.0/10` | RFC 6598，运营商级 NAT，Miniflux 曾漏掉 |
| 基准测试/文档 | `198.18.0.0/15`, `192.0.2.0/24`, `198.51.100.0/24`, `203.0.113.0/24` | 可能被内部网络使用，不能当公网 |
| 组播/保留 | `224.0.0.0/4`, `240.0.0.0/4`, `ff00::/8` | 不应由抓取器访问 |
| IPv4-mapped IPv6 | `::ffff:169.254.169.254` | 比较前先 `Unmap()` 成 IPv4 |
| NAT64 | `64:ff9b::/96`, `64:ff9b:1::/48` | 低 32 位嵌入 IPv4，必须取出再检查 |
| 过渡/隧道 | `2002::/16`（6to4）、`2001::/32`（Teredo） | 直接拒绝最省事 |
| 云元数据特殊地址 | `168.63.129.16`（Azure WireServer）、`192.0.0.192`（Oracle）、`100.100.100.200`（部分阿里云环境） | 不一定落在 RFC1918，需显式处理 |
| 已废弃站点本地 | `fec0::/10` | Miniflux 2026-11 公告明确提到 |

判断标准应尽量使用 **IANA Special-Purpose Address Registry 的 “Globally Reachable = False”**，而不是只依赖语言标准库的 `IsPrivate()`。Go 的 `netip.Addr.IsPrivate` 文档明确说明它“不是安全属性，不应用于访问控制”。[Go netip 文档](https://pkg.go.dev/net/netip) [IANA IPv4 注册表](https://www.iana.org/assignments/iana-ipv4-special-registry) [IANA IPv6 注册表](https://www.iana.org/assignments/iana-ipv6-special-registry)

### 2.3 推荐的校验顺序

1. **只允许 `http` 和 `https`。** 不接受 `file:`、`data:`、`gopher:`、`ftp:`、`dict:` 等。Feed 认证信息不要塞进 URL，改成独立字段。
2. **严格解析 URL。** 拒绝控制字符、反斜杠歧义、非法 userinfo、空 host、超长 URL；对同一 URL 不要用两套解析器得出不同 host。OWASP 特别提醒 `http://example.com\@evil.com` 这类解析器分歧。[OWASP SSRF](https://cheatsheetseries.owasp.org/cheatsheets/Server_Side_Request_Forgery_Prevention_Cheat_Sheet.html)
3. **默认只允许 80/443。** 如果必须支持自定义端口，用显式 allowlist；否则抓取器会变成端口扫描器。
4. **解析 A 和 AAAA，所有返回地址都要检查。** 先 `Unmap()`，再处理 NAT64/6to4；只要有一个地址不是全局可达，就拒绝整个主机，避免“公网 + 内网”混合解析。
5. **连接已校验的 IP，保留原 Host/SNI。** 不要“检查一次域名，再让 HTTP 客户端重新解析一次”；DNS rebinding 就发生在这两步之间。Go 可用 `net.Dialer.Control`/`ControlContext` 在真正 `connect` 前检查实际地址；但注意它看到的是 socket 目标，走代理时看到的是代理地址，不是最终目标。
6. **每次重定向都重新执行完整校验。** 限制 3–5 跳；跨主机重定向时删除 `Authorization`、Cookie 和代理认证；HTTPS 降 HTTP 时不要继续携带凭据。
7. **网络层兜底。** 在 Docker/主机/云网络层阻断私网、链路本地和 metadata。应用层是 UX 和第一道防线，不是最终安全边界。
8. **测试矩阵。** 至少覆盖：`127.0.0.1`、`0.0.0.0`、`::1`、`::ffff:169.254.169.254`、NAT64 映射、`100.64/10`、`198.18/15`、`168.63.129.16`、302 到内网、DNS 先公网后内网、十进制/八进制 IP、反斜杠 URL、IPv6 zone ID。

### 2.4 DNS rebinding 的关键

“先解析一次，检查 IP，再发请求”不够，因为 HTTP 客户端可能再解析一次。正确做法是：

- 解析一次；
- 只连接已验证的 IP；
- 请求 URL 的 Host 和 TLS SNI 仍使用原域名；
- 证书校验不能关闭；
- 重定向、重试、Happy Eyeballs 的每个连接都重新应用同一策略。

OWASP 明确建议“连接到已验证地址，同时保留 Host、SNI 和证书校验”，并指出单独的域名 allowlist 不能阻止 DNS rebinding。[OWASP SSRF](https://cheatsheetseries.owasp.org/cheatsheets/Server_Side_Request_Forgery_Prevention_Cheat_Sheet.html)

### 2.5 SOCKS5：`socks5` 与 `socks5h` 的区别

以 curl 的语义为例：[curl SOCKS 文档](https://everything.curl.dev/usingcurl/proxies/socks.html)

| 模式 | DNS 在哪解析 | SOCKS 目标地址 | 应用能否做 IP 级 SSRF 校验 | 建议 |
|---|---|---|---|---|
| `socks5://` | 客户端本地 | IPv4/IPv6 地址 | 可以，前提是库确实发送已解析 IP | 默认更安全；本地校验后把 IP 交给代理 |
| `socks5h://` | 代理端 | 域名（DOMAINNAME） | 基本不能；应用只看到域名 | 仅在代理/防火墙能阻断私网和 metadata 时使用 |

SOCKS5 协议本身允许 `ATYP=IPv4`、`IPv6` 或 `DOMAINNAME`，代理可以自行决定是否解析。[RFC 1928](https://www.rfc-editor.org/rfc/rfc1928.html)

**关键结论：**

- `socks5h` 的隐私优势是避免本地 DNS 泄露，但它把“目标 IP 是否私网”的判断交给了代理。NanoRSS 应用层即使写了 IP 黑名单，也看不到代理最终连到哪个 IP。
- 如果 NanoRSS 声称“支持 SOCKS5 且防 SSRF”，不能只支持 `socks5h` 然后依赖应用层 URL 检查。必须二选一：
  - 默认 `socks5` + 本地解析 + IP 校验 + 发送 IP；或
  - `socks5h` + 明确要求代理侧 egress ACL，并在 UI/文档中说明“SSRF 边界在代理”。
- 实现时不要相信 scheme 名称，要验证所选 SOCKS 库实际发送的 ATYP。不同库对“本地解析/远端解析”的默认行为可能不同，这一点**未核实到具体库**。
- 只允许 `CONNECT`，不需要 UDP ASSOCIATE/BIND；代理地址必须是管理员静态配置，不能由 Feed 内容控制。
- 代理 URL 里的用户名/密码要单独存储、加密、日志脱敏；不要把 `socks5://user:pass@host` 原样写日志。

Miniflux 2.3.0–2.3.3 的 CVE-2026-108735 就是“per-feed proxy URL”绕过私网限制：攻击者把 Feed 的 `proxy_url` 指向 loopback/内网，代理请求就打到内部服务。[VulnCheck 公告](https://www.vulncheck.com/advisories/miniflux-2.3.0-through-2.3.3-ssrf-via-per-feed-proxy-url) [Miniflux 2.3.4 release](https://github.com/miniflux/v2/releases/tag/2.3.4)

**产品建议：MVP 不提供 per-feed proxy，只提供全局管理员配置的 SOCKS5。** 这样代理不是 Feed 内容可控字段，攻击面小很多。

### 2.6 媒体代理签名不等于 SSRF 防护

Miniflux 的媒体代理使用 HMAC 签名 URL，但 2026-01 的 CVE-2026-21885 仍然可以访问 localhost/私网/metadata，因为签名只证明“这个 URL 是服务端生成的”，没有限制目标 IP。修复版才补上目标主机限制。[GHSA-xwh2-742g-w3wp](https://github.com/miniflux/v2/security/advisories/GHSA-xwh2-742g-w3wp)

所以媒体代理必须：

- 生成签名 URL 时校验目标；
- 真正抓取时再校验一次；
- 重定向再校验；
- 不因为“签名有效”就跳过 SSRF 检查；
- 对公开展示页的匿名图片请求同样适用。

---

## 3. XSS、第三方 HTML、CSP、iframe 与媒体隐私

### 3.1 典型 XSS 入口

- Feed 标题、作者、分类名、条目摘要。
- 条目正文 HTML。
- enclosure 链接、下载链接。
- favicon/SVG。
- iframe `src`、`srcdoc`。
- 媒体代理错误页（把上游错误原样回显）。
- 公开页的标题、描述、Open Graph 元数据。

FreshRSS 2026 的多个公告都说明：**HTML 注入不一定立刻是 XSS，但它可以和其他缺陷组成攻击链**。例如 HTML 注入 + 可复用的 CSRF token 表单，最终导致 API 密码被重置。[GHSA-cgqh-mxr9-mx7h](https://github.com/FreshRSS/FreshRSS/security/advisories/GHSA-cgqh-mxr9-mx7h)

### 3.2 推荐 HTML 处理管线

1. 用 HTML5 解析器解析，不用正则“删 `<script>`”。
2. 使用维护中的 allowlist sanitizer：
   - Go 可用 `bluemonday`；
   - 浏览器端可用 DOMPurify；
   - OWASP 推荐 DOMPurify 作为 HTML sanitizer 的代表。[OWASP XSS](https://cheatsheetseries.owasp.org/cheatsheets/Cross_Site_Scripting_Prevention_Cheat_Sheet.html)
3. 只允许结构元素：`p`、`br`、标题、列表、引用、`pre/code`、`em/strong`、`a`、`img`、`figure`、表格等。
4. 删除或禁用：
   - `script`、`iframe`、`object`、`embed`、`form`、`input`、`button`、`textarea`、`select`；
   - `meta`、`link`、`base`；
   - `style` 属性/元素；
   - `svg`、`math`；
   - `srcdoc`、`srcset`、`ping`、`download`；
   - `id`、`class`、`data-*`（减少 DOM clobbering 和 CSS 攻击面）。
5. 属性只保留最小集：`href`、`src`、`alt`、`title`、`width`、`height`、`colspan`、`rowspan`、`datetime` 等。
6. URL 属性用解析器判断 scheme：
   - 只允许 `http`/`https`；
   - 拒绝 `javascript:`、`data:`、`vbscript:`、`file:`；
   - 不靠字符串前缀判断；
   - 外链加 `rel="noopener noreferrer"`，不要信任 Feed 提供的 `target`。
7. 所有非 HTML 字段（标题、作者、分类名、错误消息）继续做上下文转义，不能因为“正文已经 sanitize”就放松。
8. 限制 HTML 大小和节点数，避免 sanitizer 本身成为 CPU/内存 DoS 入口。

DOMPurify 也出现过 mXSS/再上下文相关漏洞，例如 2026 年的 CVE-2026-65914。说明 sanitizer 不是“装上就永久安全”：要锁版本、跟进安全更新、避免“先 sanitize 再在另一种上下文重新解析”。[DOMPurify 公告](https://github.com/advisories/GHSA-h8r8-wccr-v5f2)

### 3.3 CSP 建议

服务端响应头示例：

```http
Content-Security-Policy:
  default-src 'none';
  script-src 'self' 'nonce-{RANDOM}' 'strict-dynamic';
  style-src 'self' 'nonce-{RANDOM}';
  img-src 'self';
  media-src 'self';
  font-src 'self';
  connect-src 'self';
  frame-src 'none';
  object-src 'none';
  base-uri 'none';
  form-action 'self';
  frame-ancestors 'none';
  upgrade-insecure-requests
```

说明：

- nonce 每次响应随机生成，不能复用。
- `strict-dynamic` 让受信任脚本动态加载的脚本继承信任；但它不能弥补 HTML 注入。[MDN script-src](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Content-Security-Policy/script-src)
- 不要使用 `unsafe-inline`、`unsafe-eval`。
- 不要只放在 `<meta>` 里；`frame-ancestors`、`sandbox` 等应以 HTTP 头为主。
- 公开页如果没有脚本，直接 `script-src 'none'` 更简单。
- `require-trusted-types-for 'script'` 可作为后续加固，但可能破坏现有前端，先评估。[W3C Trusted Types](https://www.w3.org/TR/trusted-types/)

媒体代理路由单独设置：

```http
Content-Security-Policy: default-src 'none'; form-action 'none'; sandbox
X-Content-Type-Options: nosniff
Cross-Origin-Resource-Policy: same-origin
```

Miniflux 2025 的媒体代理 XSS 就是因为 `/proxy/*` 的 CSP 太弱；修复后改成 `default-src 'none'; form-action 'none'; sandbox;`。[GHSA-cq88-842x-2jhp](https://github.com/miniflux/v2/security/advisories/GHSA-cq88-842x-2jhp)

### 3.4 iframe 规则

- MVP 最好 **不渲染第三方 iframe**。
- 如果必须支持“完整网页”视图，放在 `sandbox=""` 的 iframe 中，默认不给予任何 token。
- **绝对不要**对同源不可信内容同时使用 `allow-scripts` 和 `allow-same-origin`；这会让内容有机会移除 sandbox。MDN 对此有明确警告。[MDN iframe](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/iframe)
- 更安全的做法是把完整文章放到独立 origin，例如 `article.example.com`，即使被 XSS 也拿不到管理站 cookie。
- `srcdoc` 也要 sandbox；它仍然是 HTML 解析入口。[MDN srcdoc](https://developer.mozilla.org/en-US/docs/Web/API/HTMLIFrameElement/srcdoc)

FreshRSS 2025 的 GHSA-f6r4-jrvc-cfmr 就是恶意 SVG favicon + `sandbox="allow-scripts allow-same-origin"` 组合成同源 XSS，最终可接管账号。[公告](https://github.com/FreshRSS/FreshRSS/security/advisories/GHSA-f6r4-jrvc-cfmr)

### 3.5 图片/媒体代理与隐私

远程图片会泄露：

- 读者 IP、User-Agent、请求时间；
- 文章被打开的事实；
- 唯一图片 URL 可能标识具体订阅者；
- `Referer` 可能带内部页面路径或公开页 slug。

建议：

- 默认代理所有远程图片；提供“阻止远程图片/点击加载”选项。
- 代理抓取时删除 `Cookie`、`Authorization`、`Referer`，使用中性 User-Agent。
- 返回给浏览器时删除上游 `Set-Cookie`、`Location` 等头，只保留必要的内容头。
- 只允许安全媒体类型；**不代理 SVG**，或至少强制下载/沙箱化。SVG 是主动内容，FreshRSS 的 favicon XSS 已经证明这一点。
- 设置 `X-Content-Type-Options: nosniff`、`Content-Security-Policy: default-src 'none'; sandbox`、`Cross-Origin-Resource-Policy: same-origin`。
- 对图片解码/缩略图生成设置像素上限，防止图片解压炸弹。
- 应用全局 `Referrer-Policy: no-referrer`；外链使用 `rel="noopener noreferrer"`。[MDN Referrer-Policy](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Referrer-Policy)
- 公开页的图片也走代理，否则访问者 IP 会直接泄露给 Feed 发布者。
- 代理 URL 使用 HMAC 签名，但签名只防篡改，不代替 SSRF 校验。

---

## 4. XML、压缩炸弹、超时与体积限制

### 4.1 XXE 与 Billion Laughs

原则：

- 默认拒绝 `DOCTYPE`。
- 禁用外部通用实体、外部参数实体、外部 DTD。
- 禁用 XInclude。
- 如果必须做 schema 校验，禁止外部 schema 访问。
- 不支持安全配置的解析器直接视为配置失败，不要“部分加固后继续解析”。

OWASP 的建议是：不需要 DTD 时就拒绝 DOCTYPE；需要 DTD 时才关闭外部实体并限制实体扩展。[OWASP XXE](https://cheatsheetseries.owasp.org/cheatsheets/XML_External_Entity_Prevention_Cheat_Sheet.html)

语言差异：

- **Go `encoding/xml`**：不处理 DTD，也不解析 DTD 中声明的实体；但这不等于“所有 XML 风险自动消失”。仍需限制深度、节点数、token 大小和总字节数。2026 年 Go 还修复过 `encoding/xml` 的递归深度保护绕过 CVE-2026-56859，说明解析器版本必须更新。[Go issue #80481](https://github.com/golang/go/issues/80481)
- **Python**：对不可信 XML 使用 `defusedxml`，并设置 `forbid_dtd=True`（如果 API 支持）。[defusedxml](https://pypi.org/project/defusedxml/)
- **Java**：关闭 DTD、外部实体、外部 DTD、XInclude；不同解析器工厂分别配置。
- **Node/其他**：确认底层 libxml2/解析器是否默认展开实体；不要假设“库默认安全”。

Billion Laughs 的本质是实体扩展放大。关闭 DTD/实体后，主要剩“超大 token、超深嵌套、超大文本”的资源耗尽问题。

### 4.2 建议的限制起点

以下是产品默认值建议，不是标准；应按真实 Feed 样本校准：

| 项目 | 建议起点 |
|---|---|
| 连接超时 | 5 秒 |
| TLS 握手超时 | 5 秒 |
| 响应头超时 | 10 秒 |
| 总请求超时 | 20 秒 |
| 响应体空闲超时 | 10 秒 |
| 最大重定向 | 3 次 |
| Feed 压缩后体积 | 5 MiB |
| Feed 解压后体积 | 15 MiB |
| 全文 HTML 解压后体积 | 5 MiB |
| URL 长度 | 8 KiB |
| 响应头大小 | 64 KiB |
| XML 深度 | 128 |
| XML 节点数 | 100,000 |
| 单 token 大小 | 1 MiB |
| 全局并发抓取 | 4 |
| 单主机并发 | 1 |
| 重试 | 2 次，指数退避 |

Miniflux 的默认值是 15 MiB 请求体和 20 秒超时，可作为参考。[Miniflux 配置文档](https://miniflux.app/docs/configuration.html)

关键点：

- `Content-Length` 可以撒谎；必须在**解压后的读取流**上再用 `LimitReader` 限制。
- 不能只看压缩比；高压缩比可能是正常文本。硬上限才是可靠边界。
- 解压算法（gzip/br/zstd）要有单独的 CPU/内存预算。
- 限制 Feed 条目数量、单条正文大小、HTML 节点数，避免解析器和 sanitizer 被拖死。
- 搜索/过滤不要使用可回溯正则；Go 的 `regexp` 是 RE2 线性引擎，相对安全；如果使用其他语言，避免用户可控的复杂正则。FreshRSS 2026 有过约 1.6 KB 搜索串导致数十秒 CPU 的公告。[FreshRSS 公告列表](https://github.com/FreshRSS/FreshRSS/security/advisories)
- 不要在请求处理 goroutine 里做无法取消的 CPU 重活；把解析/清洗放到有并发上限的 worker 池。

### 4.3 XML 之外

- JSON Feed 也要限制深度、字符串长度、数组长度。
- HTML 解析同样会吃 CPU/内存；sanitizer 前先做大小和节点数上限。
- 不要把上游 XML 原文直接回显到错误页；错误信息也要转义。
- 如果使用 XSLT，禁用外部文档和网络访问；RSS 阅读器通常不需要 XSLT。

---

## 5. 认证：单用户密码、Passkey、OIDC、反向代理头

### 5.1 密码：服务端 Argon2id，禁止客户端哈希挑战

推荐：

- 浏览器通过 TLS 发送原始密码；服务端用 Argon2id 校验。
- 不要做“浏览器先 hash、服务端再 verify 浏览器给的 hash”的挑战协议。FreshRSS 2026 的严重漏洞就是服务端把浏览器提供的 challenge 当成 hash 传给 `password_verify()`，攻击者用 DES 格式让 PHP 只比较前 8 字节，最终无密码登录管理员。[GHSA-8pvw-w7w8-vjj7](https://github.com/FreshRSS/FreshRSS/security/advisories/GHSA-8pvw-w7w8-vjj7)
- 密码只在服务端哈希，客户端哈希值一旦泄露就是“等价密码”。

Argon2id 参数：

- OWASP 当前最低建议：19 MiB 内存、2 次迭代、并行度 1。[OWASP Password Storage](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html)
- 对自托管单用户，建议至少 64 MiB、3 次迭代、并行度 1，或按机器校准到单次约 100–300 ms。
- 限制并发哈希数量（例如 1–2 个），否则登录接口本身可被用来打满内存/CPU。
- 密码最大长度设上限（如 1024 字节），避免超长输入 DoS；不要静默截断。
- 无 MFA 时建议至少 15 字符；有 MFA 时至少 8 字符；做常见密码/泄露密码黑名单。
- 参数升级后在成功登录时透明重哈希。
- 修改密码要求当前密码，并撤销其他会话。Miniflux 2026-11 的公告就是因为修改密码不要求当前密码、也不撤销旧会话。[GHSA-ch38-3q93-fwg8](https://github.com/miniflux/v2/security/advisories/GHSA-ch38-3q93-fwg8)

### 5.2 Passkey / WebAuthn

如果做 Passkey：

- 使用维护中的 WebAuthn 服务端库，不自己解析 CBOR/COSE。
- RP ID 用最窄的稳定域名；origin 使用精确 allowlist，不能从请求头动态构造。
- challenge 至少 16 字节随机、一次性、短过期，并绑定 ceremony、账号、RP ID、origin。
- 作为主认证时要求 `userVerification=required`，并验证返回的 UV flag。
- 使用 discoverable credential；user handle 不透明，不含用户名/邮箱。
- 注册、删除、恢复方式变更都要求近期重新认证。
- 支持多个 Passkey；提供一次性恢复码。
- 失败不能静默降级到更弱方式。
- 签名计数器只作为风险信号，不要一律锁死。

OWASP Passkey Cheat Sheet 对这些点有完整清单。[OWASP Passkey Security](https://cheatsheetseries.owasp.org/cheatsheets/Passkey_Security_Cheat_Sheet.html) [W3C WebAuthn L3](https://www.w3.org/TR/webauthn-3/)

### 5.3 OIDC

如果支持 OIDC：

- 使用 Authorization Code + PKCE。
- 校验 `state`、`nonce`、`iss`、`aud`、`exp`、签名和 redirect URI。
- `state` 绑定浏览器会话，`nonce` 一次性。
- 用 `(iss, sub)` 作为稳定身份，不要只用 email。
- 默认不自动创建用户；预绑定允许的 identity。
- 管理员组映射只信任已验证的 claim，不从用户可改字段推断。
- OIDC 回调的 `SameSite` 要实际测试；通常 session 用 `Lax`，独立 state cookie 用 `Lax/Strict`。
- Miniflux 2026 曾修复 OAuth 账号绑定漏洞，说明“把任意 OAuth identity 绑到已有账号”是现实风险。[Miniflux 2.3.1 release](https://github.com/miniflux/v2/releases/tag/2.3.1)

参考：[OpenID Connect Core](https://openid.net/specs/openid-connect-core-1_0.html)、[RFC 9700 OAuth 安全最佳实践](https://www.rfc-editor.org/rfc/rfc9700.html)

### 5.4 反向代理头认证

如果支持 `Remote-User` / `X-Forwarded-User`：

- 只信任明确配置的代理 IP/CIDR。
- 在边缘代理删除客户端传入的同名头。
- 最安全的是只监听 localhost/Unix socket，或额外要求一个共享 secret/mTLS。
- `X-Forwarded-For`、`X-Forwarded-Proto`、`X-Real-Ip` 同样只能来自可信代理。
- 默认关闭远程用户自动创建；先验证身份映射。
- 一旦启用代理认证，要确认没有绕过路径（直接访问后端端口、旧 API、健康检查）。

Miniflux 的 `TRUSTED_REVERSE_PROXY_NETWORKS` 就是为此存在；2026 年还修复过从 `X-Forwarded-For` 右侧取 IP 以防止伪造。[Miniflux 配置](https://miniflux.app/docs/configuration.html) [Miniflux 2.3.5](https://miniflux.app/releases/2.3.5.html)

### 5.5 会话 Cookie

推荐：

```http
Set-Cookie: __Host-nanorust_session=<256-bit-random>;
  Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=2592000
```

- `__Host-` 前缀要求 `Secure`、`Path=/`、无 `Domain`，可防止子域覆盖。[MDN Set-Cookie](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Set-Cookie)
- `HttpOnly` 防 JS 读取。
- `SameSite=Lax` 兼顾 OIDC 回跳；如果没有 OIDC，可用 `Strict`。
- 登录成功、权限变化、密码/Passkey 变更后轮换 session ID。
- 服务端存 session 的哈希，不存明文 token。
- 空闲超时 + 绝对超时；登出用 POST + CSRF。
- 不要用 URL 传 session。
- 公开页必须使用不同的 host，确保 `__Host-` cookie 不会带到公开页。

### 5.6 CSRF

- 使用同步器 token（session 绑定），放表单隐藏字段或自定义请求头；不要只放 cookie。
- 同时校验 `Origin` 和 `Sec-Fetch-Site`。
- 所有状态变更必须 POST/PUT/DELETE，不能 GET。
- 登录也要防 CSRF（login CSRF）。
- `SameSite` 是纵深防御，不是唯一防线。
- 敏感操作（改密码、加 Passkey、创建 API Token、开启公开页、绑定 OIDC）要求重新认证。
- HTML 注入可以“借用”页面上已有的 CSRF token 表单，因此不能把 CSRF token 当成 XSS 的替代品。FreshRSS 的 API 账号接管链就是例子。[GHSA-cgqh-mxr9-mx7h](https://github.com/FreshRSS/FreshRSS/security/advisories/GHSA-cgqh-mxr9-mx7h)

### 5.7 登录限速与 TOTP

- 按 IP 和账号双维度限速；持久化计数，重启不清零。
- 未知用户也执行一次 dummy Argon2 校验，避免用户名枚举和时序差异。
- 渐进延迟优于永久锁定，避免攻击者故意锁死管理员。
- 全局限制 Argon2 并发，防止登录接口变成内存炸弹。
- 反向代理后的真实 IP 只从可信代理头取。
- TOTP：30 秒步长、6 位、允许 ±1 个窗口、每个 counter 只能用一次；种子加密存储；提供恢复码。
- TOTP 不抗钓鱼，Passkey 优先；不要把 TOTP 宣传成“最强 MFA”。

参考：[OWASP Authentication](https://cheatsheetseries.owasp.org/cheatsheets/Authentication_Cheat_Sheet.html)、[OWASP Session Management](https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html)、[OWASP CSRF](https://cheatsheetseries.owasp.org/cheatsheets/Cross-Site_Request_Forgery_Prevention_Cheat_Sheet.html)、[RFC 6238](https://www.rfc-editor.org/rfc/rfc6238.html)

---

## 6. 机密存储：GitHub Token、代理密码、SQLite

### 6.1 先明确威胁模型

| 攻击者能力 | 字段加密是否有用 |
|---|---|
| 只拿到 SQLite 文件/备份 | 有用 |
| 拿到数据库 + 同目录密钥文件 | 基本没用 |
| 拿到容器/主机 root | 没用，进程能解密 |
| 拿到内存 dump | 没用 |
| 拿到日志 | 取决于脱敏 |

所以不要宣称“数据库加密后即使服务器被黑也安全”。它主要防离线窃取和备份泄露。

### 6.2 方案对比

| 方案 | 优点 | 缺点 |
|---|---|---|
| 明文 SQLite | 简单 | 不可接受 |
| 全盘/卷加密 | 防磁盘丢失 | 运行时无保护；备份可能未加密 |
| SQLCipher | 页面级 AES-256，WAL 也加密 | 独立 fork，集成/构建复杂；密钥仍在进程内 |
| SQLite SEE | 官方商业扩展 | 源码许可约 2000 美元，不适合普通开源项目默认依赖 |
| 应用层字段 AEAD | 只加密敏感字段，可控、可轮换 | 需要自己做密钥管理和迁移 |

SQLite 本身不提供透明加密；SEE 是商业扩展。[SQLite SEE](https://www.sqlite.org/com/see.html) [SEE 购买页](https://sqlite.org/purchase/see) SQLCipher 是独立 fork，支持 256-bit AES，并说明 WAL 页数据也使用数据库密钥加密。[SQLCipher 设计](https://www.zetetic.net/sqlcipher/design/) [SQLCipher README](https://github.com/sqlcipher/sqlcipher)

**推荐：应用层字段加密优先。** 如果 NanoRSS 使用纯 Go SQLite 驱动，SQLCipher 的集成成本可能较高（未核实具体驱动）。

### 6.3 KEK/DEK 设计

推荐信封加密：

- **KEK**：32 字节随机密钥，来自 Docker secret 或只读文件（如 `/run/secrets/nanorust_kek`），权限 0400；不要放环境变量，`docker inspect` 能看到 env。
- **DEK**：32 字节随机数据密钥，用 KEK 包裹后存 SQLite 的 `keyring` 表；记录 `key_id`、版本、创建时间。
- 每个敏感字段用 DEK 做 AEAD：
  - AES-256-GCM 或 XChaCha20-Poly1305；
  - 每次加密随机 nonce；
  - AAD 绑定 `table`、`row_id`、`column`、`version`，防止密文被搬到另一行；
  - 存 `key_id`、nonce、ciphertext、版本。
- 加密字段至少包括：GitHub Token、代理密码、Feed 的 Authorization、TOTP 种子、恢复码哈希/加密值。
- 会话 token、API key 只需要验证，不需要解密：存 HMAC/SHA-256 哈希即可。
- 密码仍然用 Argon2id，不用可逆加密。

密钥轮换：

- **轮换 KEK**：只重新包裹 DEK，不重加密业务数据。
- **轮换 DEK**：生成新 DEK，后台逐行重加密；旧 DEK 保留到全部迁移完成。
- 保留 `key_id`，支持双版本读取。
- 轮换前备份；轮换后验证旧数据可读、新数据可读、回滚路径明确。
- KEK 丢失 = 数据不可恢复；必须单独备份 KEK，且不要和数据库备份放同一位置。

OWASP 的 Key Management / Cryptographic Storage 对 KEK/DEK 轮换有对应建议。[OWASP Cryptographic Storage](https://cheatsheetseries.owasp.org/cheatsheets/Cryptographic_Storage_Cheat_Sheet.html) [OWASP Key Management](https://cheatsheetseries.owasp.org/cheatsheets/Key_Management_Cheat_Sheet.html)

### 6.4 GitHub Token 的特殊要求

- 优先使用 fine-grained PAT，公共仓库只读；GitHub 文档说明 fine-grained PAT 始终包含对所有公共仓库的只读访问。[GitHub PAT 文档](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/managing-your-personal-access-tokens)
- 不要用 classic `public_repo`（它包含写权限）；如果必须用 classic，选择无 scope 的只读公共访问，并设置过期时间。
- 一个 Token 只用于一个目的/身份；多个 Token 用于配额隔离、故障切换和不同账号，不要用来规避 GitHub 滥用限制。
- Token 只发送给 `api.github.com` 或明确配置的 GitHub Enterprise API host；跨主机重定向不得携带 `Authorization`。
- 使用 `Authorization: Bearer <token>`，不要放 URL 查询参数。
- 记录 Token 标签、最后 4 位、创建/最后使用时间、速率限制状态；保存后不再完整显示。
- 处理 401/403/429 和 `x-ratelimit-*`，按 GitHub 要求退避；继续打限流接口可能导致集成被封。[GitHub 速率限制](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api)

### 6.5 日志脱敏

必须脱敏：

- `Authorization`、`Cookie`、`Set-Cookie`。
- URL 的 userinfo、查询参数中的 `token`、`key`、`secret`、`password`、`sig`、`code`。
- SOCKS5 密码、GitHub Token、TOTP、恢复码、session ID、CSRF token。
- Feed 错误消息中可能带出的完整 URL。

建议：

- 结构化日志，只记录事件和必要的非敏感元数据。
- 不记录请求/响应 body。
- 错误页不回显上游原始内容；如果管理界面展示日志，也要转义。
- 日志分级和保留期；公开页 slug 如果视为能力 URL，也要避免完整记录。
- 参考 OWASP Logging Cheat Sheet。[OWASP Logging](https://cheatsheetseries.owasp.org/cheatsheets/Logging_Cheat_Sheet.html)

---

## 7. 公开展示页：默认关闭、独立投影、独立 origin

### 7.1 信息泄露面

公开展示页最容易泄露：

- Feed 原始 URL（可能含 `?token=`、Basic Auth、内部主机名）。
- Feed 的 `site_url` / 图标 URL（可能是内网地址）。
- 私有分类名、标签、笔记、收藏。
- 未读/已读状态、阅读时间、抓取错误。
- 内部 ID、数据库 ID、Feed ID。
- 管理员用户名、OIDC subject、Token 标签。
- 通过图片/外链泄露访问者 IP 和公开页 URL。

FreshRSS 1.31.0 的 changelog 明确包含“修复向匿名读者泄露 Feed 凭据”的条目，这说明“公开展示”与“后台模板复用”很容易把认证信息带出去。[FreshRSS CHANGELOG](https://github.com/FreshRSS/FreshRSS/blob/edge/CHANGELOG.md)

### 7.2 推荐模型

- **默认关闭**：新建 Feed/分类不自动公开。
- **显式选择**：用户勾选要公开的 Feed 或分类；不要用“除了隐藏的以外都公开”。
- **独立投影 DTO**：只查询公开字段，禁止 `SELECT *` 后直接套后台模板。
- **独立 host**：例如 `app.example.com` 与 `share.example.com`。`__Host-` session cookie 只属于 app host；公开页没有管理员会话。
- **独立路由**：公开 host 不提供 `/settings`、`/api`、`/admin`、`/metrics`。
- **独立 CSP**：公开页可以比管理站更严格；没有脚本时 `script-src 'none'`。
- **独立缓存策略**：
  - 管理页：`Cache-Control: no-store`；
  - 公开页：可 `public, max-age=60`，但绝不能缓存带用户状态的内容；
  - 公开/私有两套缓存键，禁止混用。
- **能力 URL**：公开页 slug 至少 128-bit 随机；支持撤销/轮换；默认 `X-Robots-Tag: noindex`；不要把 slug 放进第三方分析或 Referer。
- **默认只展示摘要**：全文公开需要用户明确选择；应用无法判断 Feed 内容是否含隐私/版权内容。
- **媒体代理**：公开页图片也走代理；否则访问者 IP 直接泄露给发布者。
- **限速/防滥用**：公开页也有限速和缓存，避免被当成 DoS 放大器。
- **外链**：`rel="noopener noreferrer"`，不要在公开页放管理员操作入口。

### 7.3 公开页 XSS 的特殊风险

如果公开页和管理站同源：

- 公开页 XSS 可能读到管理站 cookie（取决于 cookie 作用域）。
- 即使 cookie 是 `HttpOnly`，也可能用 CSRF/同源请求打管理 API。
- 公开页的第三方内容会扩大攻击面。

因此“独立域名”不是洁癖，而是把公开内容放进一个低权限 origin。若无法使用独立域名，至少：

- 公开页不加载任何管理员 JS；
- 公开页和管理 API 使用不同的 cookie 名/路径；
- 公开页 CSP 更严格；
- 所有公开内容经过同一 sanitizer；
- 公开页路由不返回任何管理数据。

---

## 8. 容器加固与供应链

### 8.1 运行时加固

推荐基线：

- **非 root**：固定 UID/GID，例如 `65532:65532`；不要依赖镜像内随机 UID。
- **只读 rootfs**：`read_only: true`；SQLite 数据目录挂载可写 volume；`/tmp` 用 tmpfs。
- **丢弃全部 capabilities**：`cap_drop: [ALL]`；监听 8080，不需要 `CAP_NET_BIND_SERVICE`。
- **禁止提权**：`security_opt: [no-new-privileges:true]`。
- **seccomp**：保留 Docker 默认 profile；不要 `seccomp=unconfined`。默认 profile 已禁用 300+ 系统调用中的约 44 个。[Docker seccomp](https://docs.docker.com/engine/security/seccomp/)
- **资源限制**：`pids_limit`、`mem_limit`、`cpus`、`ulimits`、tmpfs `size`；防止解压/解析 DoS 拖垮主机。
- **网络**：不要 `host` 网络；不要挂 Docker socket；不要 `privileged`；只发布 `127.0.0.1:8080`，由反向代理做 TLS。
- **tmpfs**：`/tmp:rw,noexec,nosuid,nodev,size=16m`。
- **日志**：输出 stdout/stderr，Docker 日志轮转，避免磁盘打满。
- **健康检查**：distroless 没有 shell，用同一个二进制提供 `healthcheck` 子命令。
- **迁移**：SQLite 迁移需要写 `/data`，不要试图写只读 `/`；迁移失败则不启动。
- **Secrets**：Docker secret/只读文件，不用环境变量；Compose 的 `secrets` 在非 Swarm 下也是文件挂载。
- **可选**：rootless Docker、AppArmor/SELinux、只读挂载 CA/时区文件。

Compose 关键片段示意：

```yaml
services:
  nanorust:
    image: ghcr.io/example/nanorust@sha256:...
    user: "65532:65532"
    read_only: true
    cap_drop: [ALL]
    security_opt:
      - no-new-privileges:true
    tmpfs:
      - /tmp:rw,noexec,nosuid,nodev,size=16m
    volumes:
      - nanorust-data:/data
    ports:
      - "127.0.0.1:8080:8080"
    pids_limit: 100
    mem_limit: 256m
    cpus: 1.0
    secrets:
      - nanorust_kek
```

### 8.2 镜像

- 多阶段构建；运行阶段用 `gcr.io/distroless/static:nonroot` 或等价最小镜像。`static` 包含 CA 证书、时区和 nonroot 用户，适合静态 Go 程序。[distroless](https://github.com/GoogleContainerTools/distroless)
- 固定基础镜像 digest，不用浮动 `latest`。
- 不在运行镜像里放编译器、包管理器、shell、源码。
- Go 构建可用 `-trimpath`；能静态链接就静态链接。
- 不要用 `ADD` 下载远程文件；构建依赖走锁文件。
- 生产不用 `debug`/`debug-nonroot` 镜像，除非临时排障。

### 8.3 SBOM、provenance、签名

发布镜像时建议：

- 构建时生成 SBOM 和 provenance：
  ```bash
  docker buildx build --sbom=true --provenance=mode=max ...
  ```
  Docker 支持 SBOM 和 provenance attestation。[Docker SBOM](https://docs.docker.com/build/metadata/attestations/sbom/) [Docker provenance](https://docs.docker.com/build/metadata/attestations/slsa-provenance)
- 用 cosign keyless 签名，并在部署/升级文档中给出验证命令；验证时绑定预期的 workflow identity 和 OIDC issuer，而不是只看“有签名”。[Sigstore Cosign](https://docs.sigstore.dev/cosign/verifying/verify/)
- 通过 GitHub Actions 生成 build provenance；目标可以是 SLSA Build L3，但不要把“有 attestation”直接等同于 L3。[SLSA](https://slsa.dev/spec/v1.2/build-provenance)
- SBOM 不是“无漏洞证明”；它只是清单。仍需漏洞扫描和 VEX/人工判断。
- 发布页提供 checksum、签名、SBOM 下载；Compose 示例用 digest 固定。

### 8.4 依赖与 CI

- Go：`go mod verify`、`govulncheck ./...`；`govulncheck` 只报告实际可达的漏洞，比单纯列依赖更有用。[Go vuln](https://go.dev/doc/security/vuln/)
- 容器：Trivy/Grype/Docker Scout 任选其一，固定扫描版本并定期更新数据库。
- 依赖更新：Dependabot/Renovate；安全更新优先于功能更新。
- GitHub Actions：
  - `permissions: contents: read` 起步；
  - 第三方 action 固定完整 commit SHA；
  - 不在 `pull_request_target` 中检出/执行不可信 PR 代码；
  - 构建 secret 不进入 provenance/SBOM；
  - 发布 job 才授予 `id-token: write` / `packages: write`。[GitHub Actions 安全](https://docs.github.com/en/actions/reference/security/secure-use)
- 构建缓存不要把敏感文件打进层；`.dockerignore` 排除 `.env`、数据库、密钥。
- 运行时 `go get`/`npm install` 一律禁止。

---

## 9. Miniflux / FreshRSS 历史公告的教训

| 时间 | 项目/公告 | 事实 | 教训 |
|---|---|---|---|
| 2023-03 | Miniflux CVE-2023-27592 | 媒体代理错误页把 `ServerError` 未转义返回；构造 `srcset` 可存储 XSS，打开坏图触发 | 错误路径也是输出路径，必须转义 |
| 2025-04 | Miniflux GHSA-cq88-842x-2jhp | `/proxy/*` CSP 太弱，代理图片可在新标签执行脚本；修复为 `default-src 'none'; form-action 'none'; sandbox` | 代理响应是不可信文档，要隔离 |
| 2025-06 | FreshRSS GHSA-f6r4-jrvc-cfmr | 恶意 SVG favicon + iframe `allow-scripts allow-same-origin` 组合成同源 XSS | 永远不要给同源不可信内容这两个 token |
| 2025-09 | FreshRSS GHSA-wm5p-7pr7-c8rw | 点击劫持诱导用户启用 UserJS / 提升管理员 | `frame-ancestors 'none'`，敏感操作要重认证 |
| 2026-01 | Miniflux CVE-2026-21885 | 媒体代理有 HMAC 签名，但没限制目标 IP，可访问 localhost/私网/metadata | 签名只防篡改，不防 SSRF |
| 2026-03 | Miniflux 2.2.18 | 修复 fetcher 的 TOCTOU/DNS rebinding、重定向目标、`100.64/10`；默认阻断私网 | 连接时校验 + 每次重定向复检 + CGNAT |
| 2026-09 | FreshRSS 1.30.0 / 1.30.1 | 默认阻断本地网络；修登录 CSRF、非远程 URI、非 HTTP/HTTPS scheme；NAT64 `64:ff9b:1::/48` 漏掉 | 地址分类表永远可能漏项，网络层要兜底 |
| 2026-10 | Miniflux 2.3.4 | per-feed `proxy_url` 绕过私网限制（CVE-2026-108735）；iframe `javascript://youtube.com` 存储 XSS；补保留地址 | 代理 URL 本身是 SSRF 入口；iframe 必须校验 scheme |
| 2026-11 | Miniflux GHSA-fxf9-xrcf-cjcm | NAT64、Azure WireServer、Oracle metadata、`198.18/15`、`fec0::/10` 未覆盖；Control 防了 rebinding，但地址表漏了 | 维护 IANA 地址表 + egress firewall，不能只靠代码 |
| 2026-10 | FreshRSS GHSA-8pvw-w7w8-vjj7 | 浏览器提供的 challenge 被当 hash，DES 降级，无密码登录管理员；无登录限速 | 服务端 Argon2id，固定算法，限速 |
| 2026-10 | FreshRSS GHSA-cgqh-mxr9-mx7h | HTML 注入 + 可复用 CSRF token 表单，重置 API 密码并接管账号 | HTML 注入可武器化 CSRF；敏感操作要当前密码/重认证 |
| 2026-11 | FreshRSS 1.31.0 | 修复向匿名读者泄露 Feed 凭据、Punycode、共享查询参数等问题 | 公开页要独立投影，不能复用后台数据 |
| 2026-11 | Miniflux GHSA-ch38-3q93-fwg8 | 修改密码不要求当前密码，也不撤销旧会话 | 密码变更必须撤销会话 |
| 2026 | Go CVE-2026-56859 | `encoding/xml` 的递归深度保护可被 `DecodeElement` 绕过，导致栈耗尽 | 解析器本身也要更新，并加自己的深度限制 |

### 反复出现的五类错误

1. **SSRF 地址表漏项**：NAT64、IPv4-mapped、CGNAT、benchmark、云 metadata 特殊地址。  
2. **“检查一次”而不是“连接时检查”**：DNS rebinding、重定向、代理 URL。  
3. **HTML 上下文错误**：标题/作者未转义、SVG、iframe、错误页、代理响应。  
4. **认证/CSRF 链式利用**：客户端哈希、可复用 token、HTML 注入、缺少重认证。  
5. **公开数据复用后台模板**：Feed 凭据、内部 URL、未读状态被匿名页带出。

---

## 10. 对 NanoRSS 的具体建议

### 10.1 推荐的安全架构

```text
浏览器
  │ TLS
  ▼
反向代理（HSTS、限流、可信代理头）
  │
  ├── app.example.com  → 管理站 / API
  │                         ├── SQLite (/data) + 字段级 AEAD
  │                         └── safehttp（唯一出站入口）
  │                               ├── 直连：DNS → IP 校验 → 连接 IP
  │                               └── SOCKS5：全局可信代理
  │
  └── share.example.com → 公开页只读投影
                            ├── 同一 sanitizer / 媒体代理
                            └── 无 session、无管理 API
```

核心原则：

- **一个出站入口**：所有 Feed、图标、图片、全文、WebSub、通知都走同一个 `safehttp`，不要每个模块自己 `http.Get`。
- **一个 HTML 管线**：所有第三方 HTML 都走同一个 sanitizer 策略；不要正文一套、摘要一套、公开页又一套。
- **一个认证中间件**：管理站/API/公开页明确区分，公开页默认无会话。
- **一个密钥服务**：所有 Token/密码通过同一 AEAD 接口读写，统一轮换和日志脱敏。

### 10.2 MVP 产品决策建议

| 领域 | MVP 建议 | 后续 |
|---|---|---|
| Feed 抓取 | 全局 `safehttp`；只允许 HTTP/HTTPS 和 80/443；3 次重定向；统一超时/体积 | 自定义端口 allowlist |
| SOCKS5 | 只支持全局管理员配置；默认 `socks5` 本地解析+IP 校验；`socks5h` 必须配代理 ACL 并明确警告 | 多代理池、按 Feed 选择 |
| per-feed proxy | **不做** | 如做，必须单独评审，绝不能让 Feed 内容决定代理地址 |
| HTML 渲染 | 阅读器模式；无脚本/iframe/style/SVG/表单；严格 allowlist | 可选沙箱全文 iframe，独立 origin |
| 图片 | 默认全部走签名媒体代理；不代理 SVG | 可选“阻止远程图片”/点击加载 |
| 认证 | 密码 + Argon2id；可选 Passkey；TOTP 后续 | OIDC、反向代理头认证 |
| 公开页 | 默认关闭；显式选择；独立域名；默认摘要 | 全文公开、公开 RSS、搜索 |
| 数据库加密 | 应用层字段 AEAD；KEK 文件/Docker secret | SQLCipher 全库加密（如确有需要） |
| 容器 | distroless nonroot、只读 rootfs、cap drop、seccomp | rootless、SELinux/AppArmor 强化 |
| 发布 | SBOM + provenance + 签名；govulncheck | SLSA L3、可复现构建、VEX |

### 10.3 必须先写的测试

- **SSRF 表驱动测试**：所有地址类别、重定向、DNS rebinding、NAT64、IPv4-mapped、`0.0.0.0`、云 metadata。
- **SOCKS5 行为测试**：确认库实际发送 IPv4/IPv6 还是 DOMAINNAME；`socks5h` 下确认应用层 IP 校验不会被误认为有效。
- **HTML XSS 语料**：`javascript:`、`data:`、`vbscript:`、SVG、`srcdoc`、`srcset`、mXSS、错误页反射。
- **认证测试**：未知用户时序、限速、CSRF、当前密码、会话撤销、Passkey 挑战重放。
- **资源限制测试**：gzip 炸弹、超深 XML、超大 HTML、超多条目、超长搜索。
- **密钥轮换测试**：KEK 轮换、DEK 轮换、旧数据读取、备份恢复。
- **公开页测试**：Feed 凭据/未读状态/内部 URL 不出现在 HTML、JSON、缓存、日志中。

---

## 11. 按优先级排序的安全基线清单

### P0：MVP 必做，未完成不应对外发布

- [ ] 所有出站请求走单一 `safehttp`，只允许 HTTP/HTTPS，默认 80/443。
- [ ] 解析 A/AAAA，`Unmap()`，拒绝非全局地址；覆盖 NAT64、IPv4-mapped、CGNAT、link-local、metadata。
- [ ] 连接已校验 IP，保留 Host/SNI/证书校验；防止 DNS rebinding。
- [ ] 每次重定向重新校验；限制 3 次；跨主机删除认证头。
- [ ] 网络层阻断私网/link-local/metadata；不使 host 网络；不挂 Docker socket。
- [ ] SOCKS5 只允许全局可信配置；明确 `socks5`/`socks5h` 的 DNS 与 SSRF 边界。
- [ ] Feed/HTML/XML 有压缩后和解压后体积、深度、节点、token、超时、并发限制。
- [ ] XML 默认拒绝 DTD/外部实体/XInclude；解析器版本保持更新。
- [ ] HTML 使用 allowlist sanitizer；删除 script/iframe/style/SVG/form 等主动内容。
- [ ] 标题、作者、分类、错误信息等所有标量字段上下文转义。
- [ ] 响应头 CSP：`default-src 'none'`、nonce、`frame-ancestors 'none'`、`base-uri 'none'`、`object-src 'none'`。
- [ ] 媒体代理：签名 + SSRF 校验 + 内容类型 allowlist + 不代理 SVG + 去 Cookie/Referer + `sandbox` CSP。
- [ ] 密码服务端 Argon2id；禁止客户端哈希挑战；修改密码要求当前密码。
- [ ] 会话 cookie `__Host-`、`Secure`、`HttpOnly`、`SameSite`；登录/权限变化轮换。
- [ ] CSRF token + Origin/Sec-Fetch-Site；登录 CSRF 也防护。
- [ ] 登录限速、dummy hash、Argon2 并发上限；密码变更撤销其他会话。
- [ ] GitHub Token/代理密码/TOTP 种子应用层 AEAD；KEK 不入库、不进日志。
- [ ] GitHub Token 只发往 GitHub API host；公共仓库只读；跨主机重定向不带 Authorization。
- [ ] 公开展示页默认关闭；独立投影；不暴露 Feed URL/认证/未读/内部 ID。
- [ ] 公开页最好独立域名；`__Host-` cookie 不共享；公开/私有缓存分离。
- [ ] 容器非 root、只读 rootfs、`cap_drop: ALL`、`no-new-privileges`、默认 seccomp。
- [ ] 数据目录可写、`/tmp` tmpfs、资源限制、日志轮转、健康检查不使用 shell。
- [ ] 发布 SBOM + provenance；镜像签名；Compose 用 digest 固定。
- [ ] `govulncheck`、依赖锁文件、GitHub Actions 最小权限与 SHA 固定。
- [ ] SSRF/XSS/认证/资源限制/密钥轮换/公开页泄露测试。

### P1：对外公开或互联网暴露前完成

- [ ] Passkey 作为主认证或强 MFA；多 Passkey + 恢复码。
- [ ] TOTP；种子加密、一次性 counter、恢复码。
- [ ] OIDC：Code + PKCE、state/nonce、精确 redirect、预绑定身份。
- [ ] 反向代理头认证：可信 CIDR、边缘删除伪造头、默认不自动建用户。
- [ ] 密钥轮换 CLI；KEK/DEK 轮换演练；备份恢复演练。
- [ ] Trusted Types / 更严格 CSP；CSP 违规报告。
- [ ] 公开页独立 origin、限速、缓存策略、`noindex`。
- [ ] 媒体代理缓存、图片像素上限、阻止 SVG 的回归测试。
- [ ] 监控登录失败、抓取失败、Key 使用、公开页异常流量。
- [ ] 备份加密；数据库和 KEK 分离保存。
- [ ] 自定义端口 allowlist；全文抓取的额外 SSRF 测试。
- [ ] 依赖扫描、镜像扫描、SBOM 差异审查。

### P2：后续增强

- [ ] per-feed SOCKS5/HTTP 代理（需单独威胁建模）。
- [ ] 私网 Feed 的显式 allowlist（默认仍拒绝）。
- [ ] SQLCipher 全库加密（若确有离线窃取威胁）。
- [ ] 硬件密钥/TPM/HSM 保护 KEK。
- [ ] SLSA Build L3、可复现构建、VEX。
- [ ] 模糊测试 XML/HTML/URL 解析器。
- [ ] 公开 RSS、公开搜索、公开 API（需独立权限模型）。

---

## 12. 风险与待决问题

1. **是否允许私网/局域网 Feed？**  
   默认阻断最安全，但会破坏自托管用户订阅 NAS/路由器 Feed 的场景。建议默认阻断，提供显式 allowlist；不要提供“关闭 SSRF 检查”的万能开关。

2. **SOCKS5 默认用 `socks5` 还是 `socks5h`？**  
   这是产品级安全取舍。`socks5` 能保留应用层 IP 校验，但本地 DNS 会泄露查询；`socks5h` 隐私更好，但应用层 SSRF 防护必须交给代理。建议默认 `socks5`，`socks5h` 需明确警告并验证代理 ACL。

3. **是否需要“完整网页”渲染？**  
   这是最大 XSS/隐私攻击面。MVP 建议只做阅读器模式；如果要做，放独立 origin + `sandbox=""`，不要同源 `allow-scripts`。

4. **公开页是否必须独立域名？**  
   强烈建议是。若只能同源，必须接受“公开页 XSS 可能打管理站”的剩余风险，并用更严格 CSP/无管理 API/无会话隔离。

5. **公开页展示摘要还是全文？**  
   默认摘要更安全，也避免版权/隐私问题；全文需要用户显式选择，并提示第三方追踪风险。

6. **认证范围：密码、Passkey、OIDC、反向代理头，MVP 做哪些？**  
   建议 MVP 密码 + Argon2id；Passkey 作为 P1；OIDC/反向代理头按部署场景做，且都要有“关闭本地认证后的恢复路径”。

7. **GitHub Token 的仓库范围？**  
   如果只订阅公共仓库，fine-grained PAT 的公共只读权限足够；如果要 GitHub Enterprise 或私有仓库，需要单独定义 host allowlist、权限和审计。

8. **SQLCipher 还是应用层字段加密？**  
   如果 NanoRSS 是纯 Go 单二进制，SQLCipher 集成可能不划算；建议应用层 AEAD。若选择 SQLCipher，要确认驱动、WAL、备份和密钥轮换都能工作（未核实）。

9. **容器网络出口如何落地？**  
   Docker 默认 bridge 仍可能访问宿主/LAN；需要主机防火墙、云网络策略或专用 egress 代理。若产品不提供可执行的 egress 方案，应用层 SSRF 防护会被用户误认为“已经安全”。

10. **NanoRSS 的实际暴露面？**  
    仅 LAN、仅 Tailscale、公网 + 公开页，风险完全不同。建议在文档中给出三种部署档位，并明确每档的必做项。

### 主要剩余风险

- **地址分类表会过期**：NAT64、云 metadata、新保留段都会变；必须跟 IANA 和网络 ACL。
- **sanitizer 会出漏洞**：DOMPurify/bluemonday 都出现过安全公告；必须锁版本、更新、回归测试。
- **字段加密不防主机攻陷**：KEK 在进程内，root 能读内存。
- **`socks5h` 容易制造虚假安全感**：应用层 IP 检查看不到最终目标。
- **只读 rootfs 与 SQLite 迁移冲突**：必须把 `/data` 设计成唯一可写数据目录。
- **公开页同源风险**：XSS 可能从公开内容升级到管理员会话。
- **Passkey 丢失**：没有恢复码/多 Passkey 会把用户锁死。
- **全文抓取**：这是最容易被低估的 SSRF 和解析 DoS 入口，建议 MVP 不做。

---

## 主要参考资料

### SSRF、SOCKS5、地址分类

- OWASP SSRF Prevention Cheat Sheet：  
  https://cheatsheetseries.owasp.org/cheatsheets/Server_Side_Request_Forgery_Prevention_Cheat_Sheet.html
- RFC 1928 SOCKS5：  
  https://www.rfc-editor.org/rfc/rfc1928.html
- curl SOCKS 代理说明：  
  https://everything.curl.dev/usingcurl/proxies/socks.html
- Go `net` Dialer：  
  https://pkg.go.dev/net
- Go `net/netip`：  
  https://pkg.go.dev/net/netip
- IANA IPv4 Special-Purpose Registry：  
  https://www.iana.org/assignments/iana-ipv4-special-registry
- IANA IPv6 Special-Purpose Registry：  
  https://www.iana.org/assignments/iana-ipv6-special-registry

### XSS、CSP、iframe、隐私

- OWASP XSS Prevention：  
  https://cheatsheetseries.owasp.org/cheatsheets/Cross_Site_Scripting_Prevention_Cheat_Sheet.html
- MDN CSP `script-src`：  
  https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Content-Security-Policy/script-src
- W3C CSP Level 3：  
  https://www.w3.org/TR/CSP3/
- MDN iframe sandbox：  
  https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/iframe
- MDN Referrer-Policy：  
  https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Referrer-Policy
- MDN Cross-Origin-Resource-Policy：  
  https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Cross-Origin-Resource-Policy
- W3C Trusted Types：  
  https://www.w3.org/TR/trusted-types/

### XML、资源限制

- OWASP XXE Prevention：  
  https://cheatsheetseries.owasp.org/cheatsheets/XML_External_Entity_Prevention_Cheat_Sheet.html
- OWASP XML Security：  
  https://cheatsheetseries.owasp.org/cheatsheets/XML_Security_Cheat_Sheet.html
- CWE-409 压缩炸弹：  
  https://cwe.mitre.org/data/definitions/409.html
- defusedxml：  
  https://pypi.org/project/defusedxml/
- Go `encoding/xml` CVE-2026-56859：  
  https://github.com/golang/go/issues/80481

### 认证、会话、CSRF

- OWASP Password Storage：  
  https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html
- OWASP Authentication：  
  https://cheatsheetseries.owasp.org/cheatsheets/Authentication_Cheat_Sheet.html
- OWASP Session Management：  
  https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html
- OWASP CSRF Prevention：  
  https://cheatsheetseries.owasp.org/cheatsheets/Cross-Site_Request_Forgery_Prevention_Cheat_Sheet.html
- OWASP Passkey Security：  
  https://cheatsheetseries.owasp.org/cheatsheets/Passkey_Security_Cheat_Sheet.html
- W3C WebAuthn L3：  
  https://www.w3.org/TR/webauthn-3/
- OpenID Connect Core：  
  https://openid.net/specs/openid-connect-core-1_0.html
- RFC 9700 OAuth 安全 BCP：  
  https://www.rfc-editor.org/rfc/rfc9700.html
- MDN Set-Cookie：  
  https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Set-Cookie

### 密钥、SQLite 加密

- OWASP Cryptographic Storage：  
  https://cheatsheetseries.owasp.org/cheatsheets/Cryptographic_Storage_Cheat_Sheet.html
- OWASP Key Management：  
  https://cheatsheetseries.owasp.org/cheatsheets/Key_Management_Cheat_Sheet.html
- OWASP Logging：  
  https://cheatsheetseries.owasp.org/cheatsheets/Logging_Cheat_Sheet.html
- SQLite SEE：  
  https://www.sqlite.org/com/see.html
- SQLCipher 设计：  
  https://www.zetetic.net/sqlcipher/design/
- SQLCipher 源码：  
  https://github.com/sqlcipher/sqlcipher

### GitHub Token

- GitHub PAT 管理：  
  https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/managing-your-personal-access-tokens
- GitHub REST 认证：  
  https://docs.github.com/en/rest/authentication/authenticating-to-the-rest-api
- GitHub 速率限制：  
  https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api
- GitHub 凭据安全：  
  https://docs.github.com/en/rest/authentication/keeping-your-api-credentials-secure

### 容器与供应链

- Docker seccomp：  
  https://docs.docker.com/engine/security/seccomp/
- Docker Compose 容器规范：  
  https://docs.docker.com/reference/compose-file/container-spec/
- Docker 构建最佳实践：  
  https://docs.docker.com/build/building/best-practices/
- distroless：  
  https://github.com/GoogleContainerTools/distroless
- Docker SBOM：  
  https://docs.docker.com/build/metadata/attestations/sbom/
- Docker provenance：  
  https://docs.docker.com/build/metadata/attestations/slsa-provenance
- Sigstore Cosign 验证：  
  https://docs.sigstore.dev/cosign/verifying/verify/
- SLSA provenance：  
  https://slsa.dev/spec/v1.2/build-provenance
- Go 漏洞管理：  
  https://go.dev/doc/security/vuln/
- GitHub Actions 安全：  
  https://docs.github.com/en/actions/reference/security/secure-use

### Miniflux / FreshRSS 公告

- Miniflux Security Advisories：  
  https://github.com/miniflux/v2/security/advisories
- Miniflux Releases：  
  https://github.com/miniflux/v2/releases
- FreshRSS Security Advisories：  
  https://github.com/FreshRSS/FreshRSS/security/advisories
- FreshRSS Changelog：  
  https://github.com/FreshRSS/FreshRSS/blob/edge/CHANGELOG.md
- Miniflux CVE-2026-21885：  
  https://github.com/miniflux/v2/security/advisories/GHSA-xwh2-742g-w3wp
- Miniflux 私网地址绕过：  
  https://github.com/miniflux/v2/security/advisories/GHSA-fxf9-xrcf-cjcm
- Miniflux iframe XSS：  
  https://github.com/miniflux/v2/security/advisories/GHSA-v673-332q-cq35
- FreshRSS NAT64 绕过：  
  https://github.com/FreshRSS/FreshRSS/security/advisories/GHSA-xw7h-4v58-4p3p
- FreshRSS DES 认证绕过：  
  https://github.com/FreshRSS/FreshRSS/security/advisories/GHSA-8pvw-w7w8-vjj7
- FreshRSS CSRF token 劫持：  
  https://github.com/FreshRSS/FreshRSS/security/advisories/GHSA-cgqh-mxr9-mx7h
- FreshRSS SVG/iframe XSS：  
  https://github.com/FreshRSS/FreshRSS/security/advisories/GHSA-f6r4-jrvc-cfmr

---

**核实边界：** 本报告以 2026-11-30 可见的一手资料为准；GitHub 安全公告仍可能更新，CVE 列表不保证穷尽。FreshRSS 1.31.1-dev / edge 条目未作为已发布稳定版依据。NanoRSS 技术栈、SOCKS5 库行为和 SQLCipher 集成情况未核实。