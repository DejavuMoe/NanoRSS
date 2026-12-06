// Zero-dependency microbenchmarks of the SPA's pure hot paths: `node web/scripts/bench.mjs` (Node 22.18+ strips the
// types of the imported .ts files itself). Prints `BENCH <name>: median=<ms>ms p95=<ms>ms`.
// lib/format.ts cannot be imported here (it needs the Svelte runes of i18n.svelte.ts); its string work is
// model/text.ts, which is benchmarked directly, plus the Intl formatters, which are rebuilt below as format.ts does.

import { createEntries } from '../src/lib/model/entries.ts';
import { bucketFeeds, grouped, hasProblem, shown } from '../src/lib/model/feeds.ts';
import { compactCount, spaced, titleWidth } from '../src/lib/model/text.ts';

const WARMUP = 5;

function bench(name, runs, f) {
  for (let i = 0; i < WARMUP; i++) f();
  const ms = [];
  for (let i = 0; i < runs; i++) {
    const t = performance.now();
    f();
    ms.push(performance.now() - t);
  }
  ms.sort((a, b) => a - b);
  const median = ms[Math.floor(ms.length / 2)];
  const p95 = ms[Math.min(ms.length - 1, Math.floor((ms.length * 95) / 100))];
  console.log(`BENCH ${name}: median=${median.toFixed(3)}ms p95=${p95.toFixed(3)}ms`);
}

async function benchAsync(name, runs, f) {
  for (let i = 0; i < WARMUP; i++) await f();
  const ms = [];
  for (let i = 0; i < runs; i++) {
    const t = performance.now();
    await f();
    ms.push(performance.now() - t);
  }
  ms.sort((a, b) => a - b);
  const median = ms[Math.floor(ms.length / 2)];
  const p95 = ms[Math.min(ms.length - 1, Math.floor((ms.length * 95) / 100))];
  console.log(`BENCH ${name}: median=${median.toFixed(3)}ms p95=${p95.toFixed(3)}ms`);
}

/* ---------- model/entries.ts ---------- */

const PAGE = 50;
const TOTAL = 2000;
const entry = (id) => ({
  id,
  feed_id: (id % 50) + 1,
  title: `Entry ${id} 的标题 with mixed text`,
  url: `https://feed.example/${id}`,
  author: null,
  summary_text: 'A short summary of the entry',
  published_at: 1_800_000_000 - id * 60,
  sort_at: 1_800_000_000 - id * 60,
  read: false,
  starred: false,
  enclosures: null,
});
// Page n holds ids n*PAGE-5 .. n*PAGE+PAGE-5 (5 already seen) so `more` has duplicates to drop.
const pageAt = (n) => {
  const from = Math.max(0, n * PAGE - (n ? 5 : 0));
  const ids = Array.from({ length: Math.min(TOTAL, (n + 1) * PAGE) - from }, (_, i) => from + i);
  return {
    items: ids.map(entry),
    next_cursor: (n + 1) * PAGE < TOTAL ? String(n + 1) : null,
    newest_cursor: 'newest',
  };
};
const pages = Array.from({ length: TOTAL / PAGE }, (_, n) => pageAt(n));
const io = {
  api: async (_method, path) => {
    const cursor = new URL(path, 'http://x').searchParams.get('cursor');
    const page = pages[cursor ? Number(cursor) : 0];
    // The store's own copy: the list mutates the items it is given.
    return { ...page, items: page.items.map((e) => ({ ...e })) };
  },
  unread: () => {},
  starred: () => {},
  recount: async () => {},
  markReadOnOpen: () => false,
};

async function fill() {
  const entries = createEntries(io);
  await entries.load({ view: 'all' });
  while (entries.next) await entries.more();
  return entries;
}

{
  const check = await fill();
  if (check.items.length !== TOTAL) throw new Error(`expected ${TOTAL} entries, got ${check.items.length}`);
}
await benchAsync('entries_append_2000_via_40_pages_dedup', 50, fill);
{
  const entries = await fill();
  const ids = Array.from({ length: 1000 }, (_, i) => (i * 7919) % TOTAL);
  bench('entries_find_1000_lookups_in_2000', 200, () => {
    for (const id of ids) if (!entries.find(id)) throw new Error('missing');
  });
}

/* ---------- model/feeds.ts ---------- */

const FEEDS = 500;
const folders = Array.from({ length: 20 }, (_, i) => ({ id: i + 1, name: `Folder ${i + 1}` }));
const feeds = Array.from({ length: FEEDS }, (_, i) => ({
  id: i + 1,
  title: `Feed ${i} ${i % 3 ? 'Daily News' : '每日新闻'}`,
  url: `https://site${i}.example/${i % 5 ? 'rss' : 'atom'}.xml`,
  folder_id: i % 25 < 20 ? (i % 25) + 1 : null,
  enabled: i % 13 !== 0,
  error_count: i % 7 === 0 ? 3 : 0,
}));
const kept = new Set(feeds.filter(hasProblem).map((f) => f.id));
bench('feeds_filter_search_500', 500, () => {
  shown(feeds, { query: 'daily', folder: 'all', kept: null });
});
bench('feeds_filter_problems_and_search_500', 500, () => {
  shown(feeds, { query: 'site1', folder: 'all', kept });
});
bench('feeds_filter_folder_500', 500, () => {
  shown(feeds, { query: '', folder: '7', kept: null });
});
bench('feeds_filter_and_group_500_in_20_folders', 500, () => {
  const list = shown(feeds, { query: 'news', folder: 'all', kept });
  grouped(folders, list, 'No folder');
  bucketFeeds(list);
});

/* ---------- format.ts / model/text.ts ---------- */

const ITEMS = 1000;
const titles = Array.from({ length: ITEMS }, (_, i) => `第${i}篇 Rust 性能优化 for 2026年12月 with ${i} 个 benchmark，测试 NanoRSS`);
const stamps = Array.from({ length: ITEMS }, (_, i) => 1_800_000_000 - i * 3600);
// What format.ts's `f()` builds, for the zh-CN interface.
const df = new Intl.DateTimeFormat('zh-CN', { month: 'long', day: 'numeric', weekday: 'long' });
const tf = new Intl.DateTimeFormat('zh-CN', { hour: '2-digit', minute: '2-digit', hour12: false });

bench('format_spaced_cjk_1000_titles', 500, () => {
  for (const t of titles) spaced(t);
});
bench('format_day_label_1000_items', 200, () => {
  for (const ts of stamps) spaced(df.format(ts * 1000));
});
bench('format_list_time_1000_items', 200, () => {
  for (const ts of stamps) tf.format(ts * 1000);
});
bench('format_title_width_1000_titles', 500, () => {
  for (const t of titles) titleWidth(t);
});
bench('format_compact_count_1000_items', 200, () => {
  for (let i = 0; i < ITEMS; i++) compactCount(i * 37, 'zh-CN');
});
