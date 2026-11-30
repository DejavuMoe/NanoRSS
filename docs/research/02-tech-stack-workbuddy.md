# NanoRSS 技术栈与架构选型调研报告

调研时间：2026-11-30 ｜ 结论基于官方文档、源码、Release/Docker Hub API 一手数据 + 本机实测（Go 1.27.4，Windows 宿主交叉编译 linux/amd64、linux/arm64）

---

## 一、结论摘要

1. **推荐 A 方案：Go + 纯 Go SQLite（modernc）+ `html/template` + htmx**。它是唯一同时满足「单二进制、`FROM scratch`、一条命令交叉编译 amd64/arm64、单人可维护」的组合。
2. **必须用 modernc 而不是 mattn**：mattn 需要 cgo/gcc，交叉编译和多架构构建立刻变成 musl 工具链问题；modernc 让 `CGO_ENABLED=0` 直接产出静态二进制。代价是二进制大约 +3.9MB、写入慢 1.5–2 倍（单用户完全可接受）。
3. **镜像体积可以做到 5–6MB（压缩后）**：实测同一套依赖（HTTP + embed + gofeed + bluemonday + modernc SQLite）编译出 11.96MB 的 amd64 静态二进制，gzip 后 5.27MB。参照物：yarr 9.5MB、Miniflux 13.7MB（alpine）/18.7MB（distroless）、FreshRSS 86.7MB。
4. **空闲内存预期 8–15MB**：同构项目 yarr（Go + SQLite，单容器）实测 ~4MB；Miniflux（Go + PostgreSQL 两容器）实测 ~49MB。NanoRSS 落在两者之间，因为依赖比 yarr 多（gofeed/bluemonday）、但比 Miniflux 少一个数据库进程。
5. **Feed 解析选 gofeed**：官方声明覆盖 RSS 0.90–2.0、Atom 0.3/1.0、JSON Feed 1.0/1.1，并明确列出对未转义标记、未声明命名空间、非法标签的容错；底层 `goxpp` 的 XML 解码器 `Strict = false`。v1.5.0 发布于 2026-09-25，2888★，MIT。
6. **HTML 清洗选 bluemonday，但要接受它「不修复畸形 HTML」**：它是纯 allowlist（安全成立），但不是 repair 型；Rust 的 ammonia 会修复再清洗（质量更好）。这是 A 方案唯一实质性的功能短板，需要写测试语料兜底。
7. **SQLite 的正确姿势是「WAL + 单写者 + 多个读者 + busy_timeout」**：官方文档明确「同一时刻只有一个写者」「读不阻塞写、写不阻塞读」，且「WAL 不能用于网络文件系统」——数据卷必须是本地盘，禁止 NFS/SMB。
8. **FTS5 可用且实测通过**（modernc v1.63.0 上 `CREATE VIRTUAL TABLE ... USING fts5` + `MATCH` 成功），但**中文是坑**：默认 `unicode61` 不切分中文，要用 `trigram` 分词器，代价是索引膨胀（未量化）。
9. **B（Go + SPA）不值得**：体积几乎不变（Preact 运行时 gzip 仅 4.7KB），真正成本是双工具链、JSON API 面、CSP/深链/缓存复杂度；只有确定要做 PWA/离线阅读时才划算。
10. **C（Rust）与 D（Bun/Zig/PHP/Java）都不适合本项目当前阶段**：Rust 内存最优但多架构构建与迭代成本最高、体积本次无法实测（标未核实）；Bun 单文件 50–100MB、Zig 无生态、PHP/Java 不是单二进制。

---

## 二、评估口径（先说清楚证据等级）

| 标记 | 含义 |
|---|---|
| **实测** | 本次在本机执行命令得到，命令与结果见文内 |
| **一手引用** | 官方文档 / 源码 / Docker Hub API / crates.io API，附 URL |
| **判断** | 我的工程判断，无直接数据 |
| **未核实** | 有说法但本次无法验证，不要当结论用 |

本次实测环境：Windows 11 宿主，Go 1.27.4 windows/amd64，`CGO_ENABLED=0 GOOS=linux GOARCH=amd64|arm64 go build -trimpath -ldflags="-s -w"`。
被测程序 = `net/http` + `//go:embed` 静态资源 + `gofeed v1.5.0` + `bluemonday v1.0.27` + `modernc.org/sqlite v1.63.0`（WAL + FTS5），即 A 方案的最小真实依赖集。
Rust 侧无法实测：本机 cargo 走 schannel 被沙箱拦截（`SEC_E_NO_CREDENTIALS`），故 C 方案的体积数字标未核实。

---

## 三、四个方案横向对比

| 维度 | A) Go + modernc SQLite + SSR/htmx | B) Go + Svelte/Preact SPA | C) Rust axum + rusqlite/sqlx | D) 其他 |
|---|---|---|---|---|
| 单二进制 | ✅ 完全静态，`CGO_ENABLED=0` | ✅ 同 A（前端资产 embed） | ✅ 需 musl target（rusqlite bundled 还要 C 编译器） | PHP ❌ / Java ❌ / Bun ✅ 但 50–100MB / Zig ✅ 无生态 |
| 二进制体积 | **实测 11.96MB（amd64）/11.38MB（arm64）** | 同 A + 约 20–100KB 前端资产 | 未核实（预估 5–10MB 静态） | Bun 50–100MB（二手来源） |
| 镜像（压缩） | **实测 gzip 5.27MB**，scratch 镜像约 5.3–5.6MB | 约 5.4MB | 未核实 | yarr(Go+mattn) **9.5MB**、Miniflux **13.7/18.7MB**、FreshRSS **86.7MB** |
| 空闲内存 | Windows 工作集 **13.2MB**，Linux 预估 8–15MB | 同 A（前端在浏览器侧，不占服务端） | 最低（外部实测 Rust 服务 7.36MB，二手） | yarr ~4MB、Miniflux+PG ~49MB、FreshRSS 16–29MB |
| 速度 | 足够；modernc 写慢 1.5–2×，读持平 | 同 A，首屏需 JS 水合 | 最快（尤其大 blob 读） | Bun 启动快、PHP 慢、JVM 冷启动差 |
| 安全 | 内存安全 + `html/template` 上下文自动转义 + allowlist 清洗 | 同 A + 需自建 JSON API 鉴权/CSP | 内存安全最强，无 GC | PHP/Java 攻击面大；Bun 需自行硬编码安全头 |
| 易维护 | ✅ 单工具链、编译秒级、贡献者多 | ⚠️ Go + Node 双工具链、双构建产物 | ⚠️ 编译慢、async 生态复杂、musl 交叉坑 | Bun/TS 生态成熟度次之；Zig 无 |
| 多架构 | ✅ 一条命令交叉编译（Miniflux Makefile 实证 GOARCH 列表） | 同 A | ⚠️ cross-rs / musl-gcc | Docker buildx 通用 |

---

## 四、逐项技术事实

### 4.1 Feed 解析库成熟度

**gofeed（Go，MIT，2888★，v1.5.0 / 2026-09-25，33 open issues）** — https://github.com/mmcdole/gofeed

- 格式覆盖（README 明示）：RSS 0.90–2.0、Atom 0.3 与 1.0、JSON Feed 1.0/1.1。
- 容错（README 明示）：未转义标记、未声明命名空间前缀、缺失/非法标签、错误日期格式，「best-effort」。
- 容错实现依据：依赖 `github.com/mmcdole/goxpp/v2`，其 README 示例即 `d.Strict = false`；`go.mod` 另含 `golang.org/x/net`、`golang.org/x/text`（用于编码探测/转换；具体代码路径我未逐行核对，标**未核实**）。
- 扩展：Dublin Core、iTunes 原生结构体，其余走 `Extensions` 树。
- 实测：解析最小 RSS 成功（`feed: t`）。
- 注意：**Miniflux 本身不用 gofeed**（其 `go.mod` 无该依赖，自带 `internal/reader`）。说明超大项目会自研，但对 NanoRSS 属于过度设计——不要学。

**feed-rs（Rust，MIT，216★，3.1.0 / 2026-11-26，仅 6 open issues）** — https://docs.rs/feed-rs

- crates.io 描述：Atom、RSS 2.0、RSS 1.0、RSS 0.x、JSON Feed。
- 文档明示「默认配置提供合理默认值，例如宽松的时间戳解析」。
- 下载量 282 万 / 近 90 天 69.8 万，活跃维护。
- 判断：成熟度「够用」但社区规模只有 gofeed 的 1/13，出问题时可查资料更少。

**结论**：两者都能覆盖 NanoRSS 需求；A 方案用 gofeed，C 方案用 feed-rs，不需要考虑第三个库。

### 4.2 HTML 清洗：bluemonday vs ammonia（关键差异）

| | bluemonday (Go) | ammonia (Rust) |
|---|---|---|
| 许可 | BSD-3-Clause | MIT OR Apache-2.0 |
| 版本/活跃度 | v1.0.27，**发布于 2024-07-04**，最后 push 2025-04 | 4.2.5 / 2026-11-13，691★，持续更新 |
| 模型 | allowlist + `x/net/html` tokenizer | allowlist + html5ever，**「Repair and secure untrusted HTML」** |
| 畸形 HTML | **明确不修复**（README: 只保证元素/属性在白名单内，「GIGO」） | 先修复再清洗 |
| 线程安全 | 策略构建不安全，构建后并发 `Sanitize` 安全 | 无共享可变状态 |
| 性能 | 快（token 流式） | README 基准：清洗一段文档 ~87µs（≈1.1 万次/秒/核） |

**这是 A 方案的真实短板**：RSS 源里畸形 HTML 很常见，bluemonday 会保留「合法但结构错乱」的标签，浏览器渲染后可能出现嵌套错位。安全性不受影响（不在白名单的一律丢弃），但保真度差。
**缓解**：存储前清洗 + 一组固定畸形样本的回归测试；若保真度要求高，先 `x/net/html.Parse` 归一化再清洗（多一次解析开销，可接受）。

实测：`bluemonday.UGCPolicy().Sanitize('<p onclick="x()">ok</p><script>bad</script>')` → `<p>ok</p>`（script 与 onclick 均被剥离）。

### 4.3 SQLite 并发与 WAL

官方文档 https://sqlite.org/wal.html 原文要点：

- 「WAL provides more concurrency as readers do not block writers and a writer does not block readers. Reading and writing can proceed concurrently.」
- 「since there is only one WAL file, there can only be one writer at a time.」
- 「WAL does not work over a network filesystem.」

落地规则（判断，基于上述事实）：

- 连接参数：`PRAGMA journal_mode=WAL; synchronous=NORMAL; busy_timeout=5000; foreign_keys=ON`。
- **写入全部串行化**：一个 writer goroutine + channel，或 `db.SetMaxOpenConns(1)` 的写连接；读走独立连接池。
- modernc 文档提醒：`database/sql` 默认**不限制连接数**，必须显式 `SetMaxOpenConns`，否则 SQLite 文件句柄与内存无界增长。
- 数据目录不能放 NFS/SMB/CIFS（Docker 命名卷或本地 bind mount）。

**驱动性能（第三方基准，2026-03-23，i7-1165G7）** — https://github.com/cvilsmeier/go-sqlite-bench

| 场景 | mattn (cgo) | modernc (纯 Go) |
|---|---|---|
| 单事务插 100 万行 | 1480ms | 2419ms |
| 查询全部 | 871ms | 758ms |
| 大行（200KB）读 | 376ms | 1094ms |
| 并发读 2/4/8 | 948/1237/2395ms | 850/1190/2061ms |

即：**写慢约 1.6×、大字段读慢约 3×、并发读略好**。对单用户 RSS（每次抓取写几十~几百行、读列表分页）完全无感。

### 4.4 FTS5 全文搜索

- FTS5 是 SQLite 内置虚表模块，提供 `bm25()`、`highlight()`、`snippet()`（https://sqlite.org/fts5.html）。
- **实测通过**：modernc v1.63.0 上建 FTS5 表、插入、`MATCH 'fts5'` 命中，无需任何 build tag。
- 设计要点：
  - 用 **external content table**（`content=''` 指向 articles），避免正文存两份；配 `AFTER INSERT/UPDATE/DELETE` 触发器同步。
  - **中文分词**：默认 `unicode61` 按空白/标点切词，中文整段会被当成一个 token，搜「安全」搜不到「安全性」。必须用 **`trigram` 分词器**（FTS5 内置，支持任意子串匹配），代价是索引显著变大（倍数未量化，标**未核实**）。
  - 若只索引标题+摘要而非全文，索引体积可控，中文场景推荐 `tokenize='trigram'` 起步。

### 4.5 迁移方案

| 方案 | 许可 | 适合度 |
|---|---|---|
| `PRAGMA user_version` + `//go:embed migrations/*.sql` 自写 ~40 行 | 无依赖 | **推荐**：单用户应用、单进程、无并发迁移需求 |
| pressly/goose（支持 `embed.FS`） | MIT | 想要现成 up/down、SQL+Go 混合时用 |
| golang-migrate | GitHub API 显示 `NOASSERTION`（实际为 MIT），需人工确认 | 偏重（CLI/驱动多），本项目不必 |

判断：自写迁移器 40 行换掉一个依赖，符合「极小」定位；只要保证「启动时单事务执行 + 版本号写入」。

### 4.6 调度与并发抓取 worker 模型

Miniflux 的实际配置是最好的参照（https://miniflux.app/docs/configuration.html，一手）：

- `WORKER_POOL_SIZE` 默认 **16** 个后台 worker；
- `POLLING_FREQUENCY` 默认 **60 分钟**（决定每轮挑多少 feed 抓取）；
- `POLLING_LIMIT_PER_HOST`：**同一域名的并发请求上限**（防止打爆单个源站）；
- `POLLING_SCHEDULER`：`round_robin`（固定轮转）或 `entry_frequency`（按过去一周更新频率动态定间隔）。

NanoRSS 建议（判断，规模更小）：

- 单 goroutine ticker（如每 10–15 分钟）→ 取出 `next_due_at <= now` 的 feed → 投递到带缓冲 channel。
- 固定 worker 池 4–8；**每域名信号量 = 1–2**；总并发上限 = worker 数。
- 每个 feed 独立退避：失败次数 × 指数退避（上限 6–24h），成功则按 feed 自身更新频率调整 `next_due_at`。
- 条件请求：存 `ETag` / `Last-Modified`，304 直接跳过解析（省 CPU、省对方带宽）。
- 超时 15s、响应体上限 5–10MB、`User-Agent` 带版本与联系方式（礼貌抓取）。
- 写入走单 writer，避免 `database is locked`。

这是「Go 里 30 行就能写对」的模型，不需要 river/gocron 这类库；若将来要持久化任务队列再考虑 river（MPL-2.0，注意文件级 copyleft）。

### 4.7 静态资源嵌入

- Go：`//go:embed` 官方指令（https://pkg.go.dev/embed），`embed.FS` + `http.FileServerFS`，模板用 `template.ParseFS`。**零构建步骤**，改 CSS 只需重新 `go build`。
- htmx 体积实测：`htmx.org@2 dist/htmx.min.js` = **51.0KB 原始 / 16.5KB gzip**（官方文档自称 ~14k min+gz，v2 略有增长）。
- Preact 10 模块：**11.4KB 原始 / 4.7KB gzip**；Alpine 3：54.6KB / 19.4KB gzip。
- 结论：前端体积不是决策因素（都 <20KB gzip），**决策因素是构建链与状态管理复杂度**。

### 4.8 镜像构建与多架构

一手事实：

- distroless 官方 README：`gcr.io/distroless/static-debian13` 约 **2 MiB**，alpine 约 5 MiB，debian 124 MiB；提供 amd64/arm64/arm/s390x/ppc64le/riscv64。
- Miniflux Makefile：`CGO_ENABLED=0 GOOS=linux GOARCH=amd64|arm64|arm(v5/v6/v7)|riscv64 go build -ldflags="-s -w"`，主构建用 `-buildmode=pie`。
- Miniflux Docker Hub：`2.3.6` 压缩 13.7MB（alpine），`2.3.6-distroless` 压缩 18.7MB，同时提供 amd64/arm64/armv6/armv7/riscv64。

**scratch 镜像的三个必须处理项**（判断 + 事实）：

1. **CA 证书**：没有 `/etc/ssl/certs/ca-certificates.crt` 就无法 HTTPS 抓 feed → 构建期从 builder 拷贝。
2. **时区**：不拷 tzdata 则只能用 UTC；RSS 时间统一存 UTC、展示层转换即可，可以不拷。
3. **健康检查**：scratch 无 shell，`HEALTHCHECK CMD curl` 不可用 → 程序内置 `nanorss -healthcheck`（读本地端口返回 0/1）。

推荐（A 方案，预测压缩体积 5.3–5.6MB）：

```dockerfile
FROM --platform=$BUILDPLATFORM golang:1.27-alpine AS build
ARG TARGETOS TARGETARCH
WORKDIR /src
COPY . .
RUN CGO_ENABLED=0 GOOS=$TARGETOS GOARCH=$TARGETARCH \
    go build -trimpath -ldflags="-s -w" -o /out/nanorss ./cmd/nanorss

FROM scratch
COPY --from=build /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/
COPY --from=build /out/nanorss /nanorss
VOLUME ["/data"]
EXPOSE 8080
ENTRYPOINT ["/nanorss"]
```

构建：`docker buildx build --platform linux/amd64,linux/arm64 -t nanorss .`

### 4.9 体积与内存：实测与引用汇总

**本次实测（2026-11-30）**

| 项目 | 数值 |
|---|---|
| 完整候选栈 amd64 | 11.96MB（gzip 5.27MB） |
| 完整候选栈 arm64 | 11.38MB（gzip 4.87MB） |
| 去掉 SQLite 驱动（仅 HTTP+embed+gofeed+bluemonday） | 8.07MB |
| → modernc SQLite 的边际成本 | **≈ +3.9MB** |
| Windows 下空闲工作集 | 13.2MB（私有提交 48.7MB，属 Windows 口径，不作 Linux 参考） |

**外部一手数据**

| 项目 | 镜像（压缩） | 内存 | 来源 |
|---|---|---|---|
| Miniflux 2.3.6（Go + PostgreSQL，2 容器） | 13.7MB / 18.7MB distroless | ~49MB（含 PG） | Docker Hub API；selfhostatlas 2026-09 实测 |
| yarr v2.9（Go + SQLite，1 容器） | 9.5MB | ~4MB，磁盘 ~33MB | Docker Hub API；selfhostatlas 2026-11 实测 |
| FreshRSS 1.31.0（PHP） | 86.7MB（apache）/ 27.2MB（alpine） | 16–29MB | Docker Hub API；selfhostatlas |
| distroless static-base | 约 2MB | — | distroless README |
| Rust 自托管 HTTP 服务 | — | 峰值 RSS 7.36MB（Raspberry Pi 5 论文） | borowiecki.dev 论文（二手，未逐页核对） |

**关键解读**：yarr 用 cgo（mattn）导致必须带 Alpine（musl），所以 9.5MB；NanoRSS 用纯 Go + scratch 反而更小（5.3MB 实测 gzip）。**「纯 Go 二进制更大」的代价被「不需要 libc 基础镜像」抵消了。**

---

## 五、四个方案详细取舍

### A) Go + SQLite + SSR + htmx —— 推荐

**得到什么**：单二进制、`FROM scratch`、5–6MB 镜像、8–15MB 内存、一条命令出 amd64/arm64、零 Node 构建链、模板即页面（改 UI 不用重学框架）。
**付出什么**：交互体验上限低（局部刷新、无客户端路由）；bluemonday 不修复畸形 HTML；modernc 写放大。
**什么时候别选它**：需要离线 PWA、复杂键盘流/无限滚动的原生级交互、或前端团队已存在且要求组件复用。

### B) Go + Svelte/Preact SPA

**得到什么**：交互最好；前后端分离便于以后做移动端复用同一套 JSON API。
**付出什么**：双工具链（Go + Node/pnpm）、CI 两段构建、embed 产物版本管理、API 面扩大（鉴权、CORS、分页、错误契约）、CSP 与首屏水合问题。体积收益≈0（Preact 4.7KB gzip）。
**判断**：单用户 RSS 阅读器 90% 的操作是「列表→文章→已读」，htmx 的 `hx-get`/`hx-swap` 足够；先 A，真需要再增量加 JS 岛（islands），不必整体 SPA。

### C) Rust（axum + rusqlite/sqlx）

**得到什么**：内存最低、无 GC 抖动、类型安全最强的 SQL（sqlx 编译期校验）、ammonia 的 HTML 修复能力优于 bluemonday。
**付出什么**：构建复杂度——`rusqlite` 的 `bundled` 特性会编译 SQLite 的 C 源码（Cargo.toml 实证），静态 musl 需要 musl target + C 编译器；`sqlx` 的 SQLite 驱动同样依赖 libsqlite3 C 库（其 README 明确「uses the libsqlite3 C library」）；async 生态传递依赖多，编译时间以分钟计；本次**无法实测体积**（cargo 被沙箱拦截），不要引用未经证实的「Rust 二进制更小」说法。
**什么时候选它**：你对 Rust 熟练、把「内存 <10MB + 零 GC」当硬指标、且愿意维护 cross 构建流水线。

### D) 其他

- **Bun/Hono + bun:sqlite**：`bun build --compile` 能出单文件，但官方文档与社区实测表明编译产物「几十 MB（常见 50–100MB）」（二手来源，具体数字**未核实**），与「极小镜像」直接冲突；SQLite 并发模型与 A 相同。
- **PHP（FreshRSS 86.7MB）**：功能最全、生态最好，但不是单二进制、需要 web server + PHP-FPM，内存与镜像都高一个量级。
- **Java（CommaFeed）**：JVM 常驻内存 100MB+ 起，冷启动慢，直接排除。
- **Zig**：标准库有 http server，但没有成熟的 RSS 解析/HTML 清洗库，等于自己写 XML 容错解析器——与「安全、易维护」相反。**判断：不推荐**。
- **.NET NativeAOT**：可出 ~10MB 单文件，但 Feed 生态弱于 Go/Rust，团队熟悉度未知，不作为候选。

---

## 六、对 NanoRSS 的具体建议

### 6.1 推荐技术栈（锁定版本）

| 层 | 选择 | 理由 |
|---|---|---|
| 语言/运行时 | Go 1.27（`CGO_ENABLED=0`） | 静态单二进制、交叉编译、招聘/贡献池大 |
| HTTP 路由 | `net/http` + `go-chi/chi/v5` | 标准库 `ServeMux` 也够；chi 提供中间件链与子路由 |
| 模板 | `html/template` + `embed.FS` | 上下文自动转义，零构建步骤 |
| 交互 | htmx 2（vendored，16.5KB gzip）+ 少量原生 JS | 局部刷新足够，避免 SPA 复杂度 |
| DB | `modernc.org/sqlite` v1.63.0 | 纯 Go、FTS5 实测可用、`CGO_ENABLED=0` |
| 迁移 | `PRAGMA user_version` + 嵌入 SQL | 40 行替代一个依赖 |
| Feed 解析 | `mmcdole/gofeed` v1.5.0 | 格式覆盖 + 容错声明最完整 |
| 净化 | `microcosm-cc/bluemonday` v1.0.27 | 唯一成熟 Go 方案；接受不修复畸形 HTML |
| 代理 | `golang.org/x/net/proxy`（SOCKS5） | 官方包，按 feed 配置独立 `http.Transport` |
| 密码哈希 | `golang.org/x/crypto/argon2` | 单用户登录，argon2id |
| 日志 | 标准库 `log/slog` | 零依赖，结构化 |
| 调度 | 自写 ticker + worker pool | 见 4.6；Miniflux 同构参数可参照 |

### 6.2 目录结构草案

```
nanorss/
├── cmd/nanorss/
│   └── main.go              # flag/env 解析、装配、-healthcheck 子命令
├── internal/
│   ├── config/              # 环境变量与默认值
│   ├── store/
│   │   ├── db.go            # 连接、PRAGMA、单写者队列
│   │   ├── migrate.go       # user_version 迁移器
│   │   ├── migrations/      # 0001_init.sql, 0002_fts.sql ...
│   │   └── queries.go       # feeds / entries / categories / shares
│   ├── feed/
│   │   ├── fetch.go         # HTTP client、SOCKS5、ETag、限额
│   │   ├── parse.go         # gofeed → 内部模型
│   │   └── sanitize.go      # bluemonday 策略（单例）
│   ├── github/
│   │   └── tokens.go        # token 池、轮转、限速预算
│   ├── scheduler/
│   │   └── scheduler.go     # ticker、退避、worker pool
│   ├── web/
│   │   ├── router.go
│   │   ├── handlers_*.go
│   │   ├── templates/*.html # html/template
│   │   └── static/          # htmx.min.js, app.css, app.js
│   └── auth/                # session cookie、argon2id、CSRF
├── deploy/Dockerfile
├── go.mod
└── README.md
```

### 6.3 关键设计决策（按需求逐条落地）

| 需求 | 落地方式 |
|---|---|
| Docker 自托管 | scratch 镜像 + `/data` 卷；`PUID/PGID` 不适用（无 shell），用 `USER 65532:65532` + bind mount 权限说明 |
| 抓取走 SOCKS5 | Feed 表存 `proxy_url`；`transportCache map[string]*http.Transport`，key 为 proxy URL；未配置则用默认 transport |
| 多个 GitHub Token | `github_tokens` 表（token 加密存 / 或环境变量数组）+ 轮转器：按剩余配额选 token，遇 401 标记失效、遇 403/429 冷却；每个 token 独立计数（GitHub 认证限额 5000/h，未认证 60/h，官方文档） |
| 部分 Feed/分类公开 | `shares` 表：`token`(随机 32 字节 base64url)、`scope`(feed/category)、`created_at`、`expires_at`；公开路由 `/s/{token}`，`noindex` + 独立 CSP + 只读 |
| 分类/文件夹 | `categories(id, name, position)`，`feeds.category_id` 可空（未分类） |

### 6.4 关键依赖清单（含 license 与维护度）

| 依赖 | 版本（2026-11） | License | 用途 | 维护度 |
|---|---|---|---|---|
| `github.com/mmcdole/gofeed` | v1.5.0 (2026-09-25) | MIT | Feed 解析 | 活跃，2888★ |
| `github.com/mmcdole/goxpp/v2`（间接） | v2.0.0 | MIT | 容错 XML 解析（`Strict=false`） | 随 gofeed |
| `github.com/microcosm-cc/bluemonday` | v1.0.27 (2024-07-04) | BSD-3-Clause | HTML allowlist 清洗 | **放缓**，3733★ |
| `modernc.org/sqlite` | v1.63.0 (2026-11-22) | BSD-3-Clause | 纯 Go SQLite | 很活跃 |
| `modernc.org/libc` / `memory` / `mathutil`（间接） | 随 sqlite | BSD-3-Clause | 纯 Go libc 层 | 随 modernc |
| `golang.org/x/net` | v0.58.0 | BSD-3-Clause | charset、proxy(SOCKS5)、html | Go 官方 |
| `golang.org/x/text` | v0.41.0 | BSD-3-Clause | 编码转换 | Go 官方 |
| `golang.org/x/crypto` | 最新 | BSD-3-Clause | argon2id | Go 官方 |
| `github.com/go-chi/chi/v5` | v5.x | MIT | 路由/中间件 | 活跃，23.2k★ |
| `htmx.org` | 2.x（vendored） | 0BSD | 前端交互 | 活跃，16.5KB gzip |

可选（按需再加，默认不加）：

| 依赖 | License | 何时需要 |
|---|---|---|
| `github.com/go-shiori/go-readability` | MIT | 做全文抓取时 |
| `github.com/jaytaylor/html2text` | MIT | 生成纯文本摘要/邮件时 |
| `github.com/pressly/goose/v3` | MIT | 不想自写迁移器时 |
| `github.com/riverqueue/river` | **MPL-2.0**（文件级 copyleft） | 需要持久化任务队列时（单用户不需要） |

### 6.5 初始数据库要点

```sql
-- 连接期 PRAGMA（每个连接都要设）
PRAGMA journal_mode=WAL;
PRAGMA synchronous=NORMAL;
PRAGMA busy_timeout=5000;
PRAGMA foreign_keys=ON;

-- FTS5（中文用 trigram）
CREATE VIRTUAL TABLE entries_fts USING fts5(
  title, summary,
  content='entries', content_rowid='id',
  tokenize='trigram'
);
```

---

## 七、风险与待决问题

### 风险（按严重度）

1. **数据卷放到网络盘会直接损坏数据库**。WAL 官方明确不支持网络文件系统。必须在 README 用加粗警告，并在启动时检测文件系统类型（`statfs` magic 判断 nfs/cifs）后拒绝启动或告警。
2. **FTS5 中文检索**：默认分词器对中文基本不可用，`trigram` 会让索引膨胀。若文章量大（10 万+），需评估索引体积；未量化。
3. **bluemonday 维护放缓 + 不修复畸形 HTML**：锁定版本 + 自带畸形语料回归测试；升级前跑测试集。
4. **单写者模型设计错误 → `database is locked`**：所有写操作必须经同一队列；OPML 批量导入要分事务小批提交（每 500 条一个事务），否则长时间持写锁。
5. **modernc 写放大**：全量导入/大清理任务耗时约为 cgo 的 1.6 倍；无用户感知，但别在请求路径里做批量写。
6. **scratch 镜像缺 CA / 无 shell**：漏拷证书 → 所有 HTTPS 抓取失败（且报错难懂）；健康检查必须内置子命令。
7. **多 token 池的边界行为**：GitHub 的次要限流（secondary rate limit）触发条件与冷却时间我没有核实；建议保守实现（403/429 一律冷却 60s 起，指数退避）。
8. **公开分享的攻击面**：一个可猜测/泄露的 token 会暴露该分类的全部历史文章。要求 32 字节随机 token、可撤销、可选过期、`noindex`、独立限流。

### 待决问题（需要你拍板，会影响选型）

1. **是否需要 PWA / 离线阅读？** 是 → B 方案权重上升；否 → 坚定 A。
2. **是否需要兼容 Google Reader API / Fever API**（给 Reeder、NetNewsWire 等客户端用）？需要 → schema 与路由要预留，工作量显著增加。
3. **全文抓取（readability）要不要做？** 要 → 增加依赖、抓取合规与资源消耗问题。
4. **数据量上限**：如果预期 >50 万条，是否需要归档/分库策略（SQLite 单库到千万级仍可行，但 FTS 与清理策略要提前设计）。
5. **架构目标**：只做 amd64/arm64（简化测试矩阵），还是也要 armv7/riscv64（Miniflux 做了，成本是 CI 时间）？
6. **Rust 的体积/内存数字缺失**：如果 C 方案仍在候选内，需要在能联网的环境补测 musl 静态构建体积与空闲 RSS，否则不该在决策里引用 Rust「更小更快」的说法。

---

## 八、参考资料

- gofeed README / go.mod：https://github.com/mmcdole/gofeed
- goxpp README（`d.Strict=false`）：https://github.com/mmcdole/goxpp
- feed-rs 文档：https://docs.rs/feed-rs ；crates.io：https://crates.io/crates/feed-rs
- bluemonday README：https://github.com/microcosm-cc/bluemonday
- ammonia README / crate：https://github.com/rust-ammonia/ammonia
- modernc.org/sqlite：https://pkg.go.dev/modernc.org/sqlite （v1.63.0，2026-11-22）
- mattn/go-sqlite3 README（cgo、`sqlite_fts5`）：https://github.com/mattn/go-sqlite3
- Go SQLite 驱动基准：https://github.com/cvilsmeier/go-sqlite-bench
- SQLite WAL：https://sqlite.org/wal.html
- SQLite FTS5：https://sqlite.org/fts5.html
- Go embed：https://pkg.go.dev/embed
- htmx 文档：https://htmx.org/docs/
- distroless README：https://github.com/GoogleCloudPlatform/distroless
- Miniflux 需求（仅 PostgreSQL ≥ 11）：https://miniflux.app/docs/requirements.html
- Miniflux 配置（worker pool / polling）：https://miniflux.app/docs/configuration.html
- Miniflux Makefile（多架构构建）：https://github.com/miniflux/v2/blob/main/Makefile
- Docker Hub API（Miniflux / yarr / FreshRSS 镜像体积）：https://hub.docker.com/v2/repositories/miniflux/miniflux/tags
- yarr：https://github.com/nkanaev/yarr
- 自托管应用空闲内存实测（2026）：https://selfhostatlas.com/reports/self-hosted-app-idle-ram-2026
- yarr vs Miniflux 实测（~4MB vs ~49MB）：https://selfhostatlas.com/compare/yarr-vs-miniflux
- GitHub REST 限流（60/h 未认证、5000/h 认证）：https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api
- rusqlite Cargo.toml（`bundled`）：https://github.com/rusqlite/rusqlite
- sqlx README（SQLite 依赖 libsqlite3 C 库）：https://github.com/launchbadge/sqlx
- Bun 单文件体积：https://bun.sh/docs/compiler/size （第三方总结：50–100MB，未核实）

---

一句话总结：**A 方案不是「最酷」的，但它是唯一在「5MB 镜像、10MB 内存、一条命令出两种架构、一个人维护」四个约束上同时成立的**；B 的收益是交互而非体积，C 的收益是内存但代价是构建，D 全部在体积或生态上不合格。

两点交代（也是风险）：Rust 侧体积/内存我未能实测（沙箱拦截 cargo 联网），报告中标了「未核实」；`_measure*` 临时构建目录因沙箱禁止删除操作仍留在本次 scratch 目录里，可直接丢弃，不影响交付物。
