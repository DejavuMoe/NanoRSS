/*
 * Synthetic fixtures for the NanoRSS prototype. Shapes follow
 * web/src/lib/api/types.ts. All hosts use reserved names (*.example).
 */
(function (win) {
  'use strict';

  var NOW = Math.floor(Date.UTC(2026, 10, 30, 6, 40) / 1000); // fixed clock
  var M = 60, H = 3600, D = 86400;

  var folders = [
    { id: 1, name: '技术', position: 1 },
    { id: 2, name: '设计', position: 2 },
    { id: 3, name: '新闻', position: 3 },
    { id: 4, name: '开源发布', position: 4 }
  ];

  function feed(o) {
    return Object.assign({
      kind: 'feed', site_url: null, user_title: null, description: null, folder_id: null,
      proxy_mode: 'inherit', proxy_id: null, enabled: true, interval_override: null,
      next_fetch_at: NOW + 25 * M, last_fetched_at: NOW - 12 * M, last_success_at: NOW - 12 * M,
      error_count: 0, last_error: null, paused_reason: null, redirect_to: null,
      created_at: NOW - 200 * D, github: null,
      fulltext: false, // fetch each new article's page and extract the text (off: keep what the feed sends)
      icon: null,      // site icon fetched by the server through the feed's network setting; null: none found
      user_agent: null, // this feed's own User-Agent; null: follow the global setting

      lang: 'zh-CN'   // RSS <language> / Atom xml:lang / JSON Feed language
    }, o, { source_title: o.source_title || o.title });
  }

  var feeds = [
    feed({ id: 1, title: 'Rust 周报', url: 'https://rust-weekly.example/feed.xml', site_url: 'https://rust-weekly.example/', folder_id: 1 }),
    feed({ id: 2, lang: 'en', title: 'Systems Notes', url: 'https://systems-notes.example/atom.xml', folder_id: 1, interval_override: 3600 }),
    feed({ id: 3, title: '前端观察', url: 'https://fe-watch.example/rss', folder_id: 1, proxy_mode: 'direct' }),
    feed({ id: 4, title: 'Type & Grid', url: 'https://typegrid.example/feed', folder_id: 2 }),
    feed({ id: 5, title: '色彩笔记', url: 'https://color-notes.example/index.xml', folder_id: 2,
      error_count: 3, last_error: 'HTTP 503 Service Unavailable', last_success_at: NOW - 2 * D, next_fetch_at: NOW + 40 * M }),
    feed({ id: 6, title: '每日简报', url: 'https://daily-brief.example/rss', folder_id: 3, proxy_mode: 'proxy', proxy_id: 1 }),
    feed({ id: 7, title: '城市与地理', url: 'https://city-geo.example/feed.xml', folder_id: 3, enabled: false,
      error_count: 10, last_error: 'dns: no such host', paused_reason: 'paused after 10 consecutive failures', last_success_at: NOW - 19 * D }),
    feed({ id: 8, lang: 'en', kind: 'github', title: 'example-org/fastq · Releases', url: 'https://github.com/example-org/fastq/releases.atom', folder_id: 4,
      github: { owner: 'example-org', name: 'fastq', kind: 'releases', branch: null, private: false } }),
    feed({ id: 9, lang: 'en', kind: 'github', title: 'example-org/fastq · Commits (main)', url: 'https://github.com/example-org/fastq/commits/main.atom', folder_id: 4,
      github: { owner: 'example-org', name: 'fastq', kind: 'commits', branch: 'main', private: false } }),
    feed({ id: 10, lang: 'en', kind: 'github', title: 'example-org/internal-tools · Releases', url: 'https://github.com/example-org/internal-tools/releases.atom', folder_id: 4,
      github: { owner: 'example-org', name: 'internal-tools', kind: 'releases', branch: null, private: true } }),
    feed({ id: 11, lang: 'ar', title: 'مدونة التصميم', url: 'https://design-ar.example/feed', proxy_mode: 'proxy', proxy_id: 1 }),
    feed({ id: 12, lang: 'en', title: 'A Very Long Newsletter Title About Distributed Systems, Databases and Everything In Between', url: 'https://long-title.example/newsletter/feed.xml?format=rss&lang=en' })
  ];

  // Synthetic site icons (data: URIs). In production they are served by NanoRSS itself, never by the source site.
  function ico(bg, shape) {
    return 'data:image/svg+xml,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect width="16" height="16" rx="3" fill="' + bg + '"/>' + shape + '</svg>');
  }
  var ICONS = {
    1: ico('#a8431f', '<circle cx="8" cy="8" r="3.5" fill="none" stroke="#fff" stroke-width="2"/>'),
    2: ico('#1f4e79', '<path d="M4 11V5h2v6zm3 0V7h2v4zm3 0V3h2v8z" fill="#fff"/>'),
    4: ico('#222', '<path d="M4 4h8v2H9v6H7V6H4z" fill="#fff"/>'),
    6: ico('#0b6e4f', '<path d="M3 5h10v1.5H3zm0 3h10v1.5H3zm0 3h6v1.5H3z" fill="#fff"/>'),
    8: ico('#30363d', '<path d="M8 3l5 9H3z" fill="#fff"/>'),
    9: ico('#30363d', '<path d="M8 3l5 9H3z" fill="#fff"/>'),
    10: ico('#30363d', '<path d="M8 3l5 9H3z" fill="#fff"/>'),
    11: ico('#6b3fa0', '<circle cx="8" cy="8" r="4" fill="#fff"/>')
  };
  feeds.forEach(function (f) { f.icon = ICONS[f.id] || null; });
  feeds[3].fulltext = true; // Type & Grid

  var unread = { 1: 12, 2: 4, 3: 0, 4: 7, 5: 0, 6: 86, 7: 0, 8: 2, 9: 23, 10: 0, 11: 3, 12: 1284 };

  function entry(id, feedId, title, ago, o) {
    return Object.assign({
      id: id, feed_id: feedId, title: title, url: 'https://' + new URL(feeds.find(function (f) { return f.id === feedId; }).url).host + '/posts/' + id,
      author: null, summary_text: null, published_at: NOW - ago, sort_at: NOW - ago, read: false, starred: false, enclosures: null
    }, o || {});
  }

  var entries = [
    entry(1041, 1, 'Rust 1.100 发布：async 闭包稳定、更快的增量编译', 18 * M, {
      author: '林知远', starred: true,
      summary_text: '本周最大的消息是 1.100 的发布。async 闭包终于稳定，增量编译在大型工作区里平均快了 18%，同时 Cargo 新增了依赖冷却期配置。'
    }),
    entry(1040, 6, '晨间简报：城市轨道交通新线路今日开通', 52 * M, {
      summary_text: '新线路全长 31.4 公里，设 22 座车站，首班车 6:00 发出。沿线三个换乘站的客流组织方案同步调整。'
    }),
    entry(1039, 2, 'Why your WAL file keeps growing (and what checkpoints actually do)', 2 * H + 5 * M, {
      author: 'M. Okafor',
      summary_text: 'A long-running reader transaction can pin the WAL indefinitely. We walk through passive, full and truncate checkpoints and how to spot the reader that is holding things up.'
    }),
    entry(1038, 8, 'fastq v2.4.0', 3 * H + 20 * M, {
      summary_text: 'Adds streaming decompression for zstd inputs, fixes a panic on empty records, and raises the MSRV to 1.98.'
    }),
    entry(1037, 4, '中文排版里的标点挤压：从规范到 CSS text-spacing-trim', 5 * H, {
      author: '周以宁',
      summary_text: '标点挤压决定了一段中文看起来是否“透气”。本文对照《中文排版需求》逐条说明浏览器当前的支持情况，以及可以先用的降级方案。'
    }),
    entry(1036, 11, 'قواعد الشبكة في تصميم الصفحات العربية', 7 * H, {
      summary_text: 'كيف نبني شبكة تصميم تراعي اتجاه الكتابة من اليمين إلى اليسار دون أن نفقد الإيقاع البصري.'
    }),
    entry(1035, 12, 'Issue #212: Consensus without the ceremony — a practical tour of leader leases, fencing tokens, clock skew budgets and the failure modes nobody tells you about', 9 * H, {
      summary_text: 'This week is a long one. We start with leases, then fencing, then the part everyone skips: what happens when the clock lies.'
    }),
    entry(1034, 6, '晚间简报：气象部门发布今冬首个寒潮蓝色预警', 21 * H, { read: true,
      summary_text: '受强冷空气影响，未来三天北方大部气温将下降 8 到 10 摄氏度。' }),
    entry(1033, 9, 'Merge pull request #418 from contributor/fix-empty-record', 23 * H, { read: true }),
    entry(1032, 1, '本周 crate 推荐：一个零依赖的 SQLite 迁移工具', 26 * H, {
      summary_text: '它只做一件事：按 user_version 顺序执行嵌入的 SQL 文件，失败时整体回滚。'
    }),
    entry(1031, 4, 'Podcast 37：可变字体的一年', 30 * H, {
      summary_text: '我们聊了可变字体在中文环境下的现状、文件体积，以及什么时候不值得用。',
      enclosures: [{ url: 'https://typegrid.example/audio/ep37.mp3', type: 'audio/mpeg', length: 48234567 }]
    }),
    entry(1030, 2, '', 2 * D + 3 * H, { summary_text: 'Short note: the benchmark numbers in last week\'s post were taken with the page cache warm. Cold numbers are about 3x slower.' }),
    entry(1029, 6, '午间简报：本市发布老旧小区改造第三批名单', 2 * D + 6 * H, { starred: true, read: true }),
    entry(1028, 1, '编译器内部：借用检查器是如何处理两阶段借用的', 3 * D, {
      summary_text: '两阶段借用让 vec.push(vec.len()) 这样的代码得以通过。本文从 MIR 层面解释它的实现。'
    }),
    entry(1012, 5, 'OKLCH 色彩空间入门：为什么等距的色阶看起来更均匀', 2 * D + 9 * H, { read: true,
      summary_text: '与 HSL 不同，OKLCH 的亮度通道和人眼感知更接近，生成色阶时每一级的视觉差异更一致。' }),
    entry(1008, 5, '暗色模式不是反色', 5 * D, { read: true, starred: true,
      summary_text: '深色背景上的高饱和色会“发光”，需要单独降低饱和度并重新检查对比度。' }),
    entry(1003, 7, '老城区的街巷命名规律', 19 * D, { read: true,
      summary_text: '从地方志里整理出的 214 条街巷名称，按来源可以分为六类。' })
  ];

  var detail = {
    1041: {
      updated_at: NOW - 10 * M,
      feed_title: 'Rust 周报',
      content_html:
        '<p>本周最大的消息是 Rust 1.100 的发布。和往常一样，可以通过 <code>rustup update stable</code> 升级。</p>' +
        '<h2>async 闭包稳定</h2>' +
        '<p>经过两年多的实验，<code>async || {}</code> 闭包终于在稳定版可用。它解决了闭包返回的 future 借用捕获变量时的生命周期问题，许多需要 <code>Box::pin</code> 的写法现在可以直接表达。</p>' +
        '<pre><code>let fetch = async |url: &amp;str| {\n    client.get(url).send().await?.text().await\n};\nlet body = fetch("https://example.com").await?;</code></pre>' +
        '<h2>增量编译</h2>' +
        '<p>在包含 200 个以上 crate 的工作区中，增量编译的中位耗时下降了 18%。主要来自查询系统的缓存改进，对小项目影响不大。</p>' +
        '<blockquote><p>如果你在 CI 中依赖 <code>CARGO_INCREMENTAL=0</code>，这次升级不会改变你的构建时间。</p></blockquote>' +
        '<h2>Cargo</h2>' +
        '<ul><li>新增 <code>resolver.incompatible-rust-versions</code> 的默认值调整；</li><li>依赖可以配置冷却期，新发布的版本在指定天数内不会被选中；</li><li><code>cargo add</code> 支持一次添加多个 feature。</li></ul>' +
        '<p>完整的变更列表见发布说明。下周我们会继续介绍 2027 edition 的筹备进展。</p>'
    }
  };

  // Full text extracted from the article page on request (entry 1040's feed only sends a summary).
  var fulltext = {
    1040: '<p>新线路全长 31.4 公里，设 22 座车站，首班车 6:00 发出，末班车 23:10 从两端同时发车。</p>' +
      '<p>沿线三个换乘站的客流组织方案同步调整：早高峰期间，换乘通道改为单向通行，站厅增设了临时导向标识。运营方表示，开通首月的发车间隔为 6 分钟，之后会根据客流缩短到 4 分钟。</p>' +
      '<h2>票价与接驳</h2>' +
      '<p>票价沿用现行的里程计价，全程最高 8 元。沿线新增 11 条接驳公交线路，其中 4 条为高峰专线。</p>' +
      '<ul><li>首班车：6:00</li><li>末班车：23:10</li><li>高峰发车间隔：6 分钟</li></ul>' +
      '<p>开通当天，部分车站的出入口仍在施工，预计下月中旬全部启用。</p>'
  };

  // Older pages of the article list, appended as the reader reaches the end of the list.
  var OLDER = [
    [6, '晨间简报：全市中小学本周五起放寒假'], [1, 'Cargo 的依赖冷却期：一个月后的回顾'], [2, 'Notes on io_uring registered buffers'],
    [6, '午间简报：两条公交线路调整走向'], [4, '字重不是越多越好：一套界面字体只需要三档'], [12, 'Issue #211: Backpressure is a feature'],
    [6, '晚间简报：周末有一次弱降雪过程'], [1, '本周 crate 推荐：只做一件事的命令行参数解析器'],
    [2, 'Measuring fsync latency without lying to yourself'], [6, '晨间简报：图书馆新馆下月试运行'], [4, '行高与字号：从 1.5 这个数字说起'],
    [12, 'Issue #210: The log is the database, again'], [6, '午间简报：老城区三条街巷恢复双向通行'], [1, '编译器内部：单态化之后发生了什么'],
    [9, 'Bump zstd to 0.14 and drop the vendored copy'], [6, '晚间简报：本周空气质量以良为主']
  ];
  var older = [[], []];
  OLDER.forEach(function (o, i) { older[i < 8 ? 0 : 1].push(entry(990 - i, o[0], o[1], (4 + i) * D + (i % 5) * H)); });

  var proxies = [
    { id: 1, name: 'warpsocks', scheme: 'socks5h', host: 'warpsocks', port: 1080, username: 'nanorss', has_password: true, feeds_using: 6, is_default: true, updated_at: NOW - 9 * D },
    { id: 2, name: '备用 HTTP', scheme: 'http', host: 'proxy.example', port: 3128, username: null, has_password: false, feeds_using: 0, is_default: false, updated_at: NOW - 40 * D }
  ];

  var proxyTests = {
    1: { ok: true, status: 200, elapsed_ms: 412, error: null },
    2: { ok: false, status: null, elapsed_ms: 10003, error: 'connect timeout' }
  };

  // One public page per instance; feeds and folders are picked by the owner.
  var publicPage = { slug: 'k7q2m4x5t3b6w6r5n2cdvzpyha', title: '公开阅读', description: '从我的订阅里挑出来的文章。', enabled: true, show_content: 'summary',
    hide_source_urls: true, noindex: true, publish_opml: false, publish_feeds: true, max_items: 50, feed_ids: [1, 2, 4], folder_ids: [4], updated_at: NOW - 2 * D };

  var githubToken = { configured: true, last4: 'a1F9', login: 'example-user', state: 'valid', validated_at: NOW - D,
    rate: { limit: 5000, remaining: 4987, reset_at: NOW + 42 * M }, cooldown_until: null };

  var settings = { default_interval: 1800, default_proxy_id: 1, retain_read_days: 30, retain_unread_days: 180, tombstone_days: 90,
    keyboard_shortcuts: true, mark_read_on_open: true, page_size: 50, fetch_favicons: true,
    user_agent: null, // null: the built-in one, which the server reports next to the settings (read-only)
    default_user_agent: 'NanoRSS/0.1.3 (+https://github.com/DejavuMoe/NanoRSS)' };

  var status = { version: '0.1.3', started_at: NOW - 3 * D - 4 * H, db_size_bytes: 50645811, https: true, fetching: 2, warnings: ['kek_in_data_dir'] };

  var candidates = [
    { url: 'https://slow-web.example/feed.xml', title: 'Slow Web · 全部文章' },
    { url: 'https://slow-web.example/notes/feed.xml', title: 'Slow Web · 短笔记' },
    { url: 'https://slow-web.example/comments/feed', title: null }
  ];

  win.FIXTURES = {
    now: NOW, folders: folders, feeds: feeds, unread: unread, entries: entries, detail: detail, fulltext: fulltext, older: older,
    proxies: proxies, proxyTests: proxyTests, publicPage: publicPage, githubToken: githubToken,
    settings: settings, status: status, candidates: candidates, username: 'reader', starred: 37
  };
})(window);
