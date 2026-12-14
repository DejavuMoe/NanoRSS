// Load and memory run. One NanoRSS against a made-up web of LOAD_FEEDS feeds, all fetched through a local SOCKS5h
// proxy as in production, driven through the API the way a day of use goes: setup, OPML import, a full fetch with
// favicons, reading, full text by hand and in the background, the public page, a second round with new articles,
// export, signing in again. Samples the process's memory throughout and fails above the budgets.
//
//   NANORSS_BIN=dist/amd64/nanorss node e2e/load/memory.ts
//
// Environment (all optional):
//   NANORSS_BIN        binary to run (default target/debug/nanorss)
//   LOAD_FEEDS         feeds to subscribe (default 120)
//   LOAD_HOSTS         hosts they are spread over (default 40; at most two fetches run per host)
//   LOAD_PROXY         socks5h (default) | socks5 | none
//   LOAD_CPUS          pin the server to these CPUs, e.g. 0-3 (the runtime sizes its thread pool by them)
//   LOAD_SETTLE_MS     idle time before the settled figure (default 2500; raise it to inspect steady RSS)
//   LOAD_OUT           write the result as JSON to this file
//   BUDGET_PEAK_MIB    fail if the peak resident set (VmHWM) is above this
//   BUDGET_STEADY_MIB  fail if the resident set after the run has settled is above this
//   BUDGET_START_MS    fail if /healthz took longer than this to answer after spawn
import { appendFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { feedShape, startOrigin, startSocks5 } from '../lib/origin.ts';
import { Api, type MemorySample, readCpuMs, readMemory, startInstance, watchMemory } from '../lib/instance.ts';

const env = process.env;
if (process.platform !== 'linux') {
  console.error('the load run reads /proc, so it runs on Linux only');
  process.exit(1);
}
const bin = path.resolve(env.NANORSS_BIN ?? path.join(import.meta.dirname, '../../target/debug/nanorss'));
const FEEDS = Number(env.LOAD_FEEDS ?? 120);
const PROXY = env.LOAD_PROXY ?? 'socks5h';
const HOSTS = Number(env.LOAD_HOSTS ?? 40);
/** Quiet spell of the background queue, and the idle settle before the steady figure. */
const QUIET_MS = Number(env.LOAD_QUIET_MS ?? 1500);
const SETTLE_MS = Number(env.LOAD_SETTLE_MS ?? 2500);
const FOLDERS = 6;
const USER = 'load';
const PASSWORD = 'correct horse battery staple';
/** Feeds that fetch full text by themselves: one with ordinary article pages, one with pages of about 1 MiB. */
const AUTO_FULLTEXT = [2, 23];

const sleep = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));
const mib = (kib: number): string => (kib / 1024).toFixed(1);

interface Phase extends MemorySample {
  name: string;
  ms: number;
  note: string;
}

interface Feed {
  id: number;
  url: string;
  icon: number | null;
  last_error: string | null;
  error_count: number;
}
interface Entry {
  id: number;
  feed_id: number;
}
interface EntryPage {
  items: Entry[];
  next_cursor: string | null;
}

const origin = await startOrigin({ hosts: HOSTS });
const proxy = PROXY === 'none' ? null : await startSocks5();
const app = await startInstance({ bin, allowPorts: [origin.port], cpus: env.LOAD_CPUS });
const watch = watchMemory(app.pid);
const api = new Api(app.base);
const phases: Phase[] = [];

async function phase(name: string, run: () => Promise<string | void>): Promise<void> {
  const t0 = performance.now();
  const note = (await run()) ?? '';
  const p = { name, ms: Math.round(performance.now() - t0), note, ...readMemory(app.pid) };
  phases.push(p);
  console.log(
    `${name.padEnd(16)} ${String(p.ms).padStart(6)} ms  rss ${mib(p.rss).padStart(5)} MiB  peak ${mib(p.hwm).padStart(5)} MiB  threads ${String(p.threads).padStart(2)}  ${note}`,
  );
}

/** Until the scheduler has nothing due or in flight, three polls in a row. */
async function fetched(timeoutMs = 180_000): Promise<void> {
  const until = Date.now() + timeoutMs;
  for (let quiet = 0; quiet < 3; ) {
    if (Date.now() > until) throw new Error('fetching did not finish');
    const s = await api.get<{ fetching: number; queued: number }>('/system/status');
    quiet = s.fetching === 0 && s.queued === 0 ? quiet + 1 : 0;
    await sleep(250);
  }
}

/** Until the background queue (favicons, full text) has sent nothing to the origin for `quietMs`. */
async function settled(quietMs: number, timeoutMs = 180_000): Promise<void> {
  const until = Date.now() + timeoutMs;
  let last = '';
  let since = Date.now();
  while (Date.now() - since < quietMs) {
    if (Date.now() > until) throw new Error('the background queue did not settle');
    const now = JSON.stringify(origin.stats);
    if (now !== last) [last, since] = [now, Date.now()];
    await sleep(200);
  }
}

/** The made-up feed index behind a subscription. */
const indexOf = (feed: Feed | undefined): number => Number(/\/feed\/(\d+)$/.exec(feed?.url ?? '')?.[1] ?? -1);

async function allEntries(): Promise<Entry[]> {
  const out: Entry[] = [];
  let cursor: string | null = null;
  do {
    const q = new URLSearchParams({ view: 'all', limit: '100' });
    if (cursor) q.set('cursor', cursor);
    const page: EntryPage = await api.get<EntryPage>(`/entries?${q}`);
    out.push(...page.items);
    cursor = page.next_cursor;
  } while (cursor);
  return out;
}

let failure: unknown = null;
let feeds: Feed[] = [];
let entries: Entry[] = [];
try {
  await phase('start', async () => `cold start ${app.coldStartMs} ms`);
  await phase('setup', () => api.setup(app.setupToken, USER, PASSWORD));

  if (proxy) {
    await phase('proxy', async () => {
      const p = await api.post<{ id: number }>('/proxies', {
        name: 'local',
        scheme: PROXY,
        host: proxy.host,
        port: proxy.port,
      });
      await api.patch('/settings', { default_proxy_id: p.id });
      return `${PROXY}://${proxy.host}:${proxy.port} is the default network`;
    });
  }

  await phase('import', async () => {
    const r = await api.request<{ imported: number }>('POST', '/api/v1/opml/import', undefined, {
      text: origin.opml(FEEDS, FOLDERS),
      type: 'text/x-opml',
    });
    return `${r.imported} feeds`;
  });

  await phase('fetch', async () => {
    await fetched();
    await settled(QUIET_MS);
    feeds = await api.get<Feed[]>('/feeds');
    const failed = feeds.filter((f) => f.last_error);
    if (failed.length) throw new Error(`${failed.length} feeds failed, e.g. ${failed[0].url}: ${failed[0].last_error}`);
    entries = await allEntries();
    return `${feeds.length} feeds, ${entries.length} entries, ${feeds.filter((f) => f.icon !== null).length} icons, origin sent ${mib(origin.stats.bytes / 1024)} MiB`;
  });

  await phase('read', async () => {
    await api.get('/counters');
    await api.get('/folders');
    await api.get('/settings');
    for (const view of ['unread', 'starred']) await api.get(`/entries?view=${view}&limit=100`);
    const folders = await api.get<{ id: number }[]>('/folders');
    for (const f of folders) await api.get(`/entries?view=unread&folder_id=${f.id}`);
    const open = entries.slice(0, 100);
    for (const e of open) await api.get(`/entries/${e.id}`);
    for (const e of open.slice(0, 50)) await api.patch(`/entries/${e.id}`, { read: true });
    for (const e of open.slice(50, 60)) await api.patch(`/entries/${e.id}`, { starred: true });
    return `opened ${open.length} entries`;
  });

  await phase('fulltext', async () => {
    // by hand, spread over the timeline: one after another, then four at once
    const own = entries.filter((e) => !AUTO_FULLTEXT.includes(indexOf(feeds.find((f) => f.id === e.feed_id))));
    const step = Math.max(1, Math.floor(own.length / 20));
    const picks = own.filter((_, i) => i % step === 0).slice(0, 20);
    let ok = 0;
    for (const e of picks.slice(0, 16)) ok += await api.post(`/entries/${e.id}/fulltext`).then(() => 1, () => 0);
    const four = await Promise.all(
      picks.slice(16).map((e) => api.post(`/entries/${e.id}/fulltext`).then(() => 1, () => 0)),
    );
    ok += four.reduce<number>((a, b) => a + b, 0);
    if (ok !== picks.length) throw new Error(`${picks.length - ok} of ${picks.length} full-text extractions failed`);
    return `${ok}/${picks.length} extracted`;
  });

  await phase('public', async () => {
    const folders = await api.get<{ id: number }[]>('/folders');
    const col = await api.post<{ slug: string }>('/collections', {
      title: 'Load',
      enabled: true,
      show_content: 'full',
      folder_ids: folders.map((f) => f.id),
    });
    let html = await api.page(`/p/${col.slug}`);
    if (!html) throw new Error('the public collection page is empty');
    const feedDocs = await Promise.all(
      ['feed.xml', 'feed.atom', 'feed.json'].map((file) => api.page(`/p/${col.slug}/${file}`)),
    );
    if (feedDocs.some((f) => !f)) throw new Error('a public feed rendered empty');
    // the links are absolute, made from the base address
    const older = new RegExp(`href="[^"]*/p/${col.slug}\\?before=([^"]+)"`);
    let pages = 1;
    for (let next = older.exec(html)?.[1]; next && pages < 5; pages++) {
      html = await api.page(`/p/${col.slug}?before=${next}`);
      next = older.exec(html)?.[1];
    }
    const article = new RegExp(`href="[^"]*/p/${col.slug}/(\\d+-[^"/?]+)"`).exec(html)?.[1];
    if (!article) throw new Error('the public page links no article');
    if (pages < 2) throw new Error('the public page did not paginate');
    await api.page(`/p/${col.slug}/${article}`);
    return `${pages} list pages, 3 feeds, 1 article page`;
  });

  await phase('round 2', async () => {
    for (const feed of feeds.filter((f) => AUTO_FULLTEXT.includes(indexOf(f)))) {
      await api.patch(`/feeds/${feed.id}`, { fulltext: true });
    }
    origin.nextRound();
    const notModifiedBefore = origin.stats.notModified;
    const pagesBefore = origin.stats.pages;
    await api.post('/feeds/refresh');
    await fetched();
    await settled(QUIET_MS);
    const before = entries.length;
    entries = await allEntries();
    if (origin.stats.notModified <= notModifiedBefore) throw new Error('round 2 got no 304: conditional GET is broken');
    if (origin.stats.pages <= pagesBefore) throw new Error('round 2 fetched no article page: automatic full text did not run');
    return `${entries.length - before} new entries, ${origin.stats.notModified} not modified`;
  });

  await phase('mark all read', async () => {
    await api.post('/entries/mark-read', { scope: { view: 'all' } });
  });

  await phase('export', async () => {
    const opml = await api.get<string>('/opml/export');
    return `${opml.length} B`;
  });

  await phase('sign in again', async () => {
    await api.post('/auth/logout');
    api.cookie = '';
    api.csrf = '';
    await api.login(USER, PASSWORD);
  });

  await phase('settle', async () => {
    await sleep(SETTLE_MS);
    return `idle ${SETTLE_MS} ms`;
  });
} catch (e) {
  failure = e;
}

watch.stop();
const final = readMemory(app.pid);
const cpuMs = readCpuMs(app.pid);
const exit = await app.stop();
await origin.close();
await proxy?.close();

const budgets: [string, number, number | undefined][] = [
  ['peak MiB', final.hwm / 1024, env.BUDGET_PEAK_MIB ? Number(env.BUDGET_PEAK_MIB) : undefined],
  ['steady MiB', final.rss / 1024, env.BUDGET_STEADY_MIB ? Number(env.BUDGET_STEADY_MIB) : undefined],
  ['cold start ms', app.coldStartMs, env.BUDGET_START_MS ? Number(env.BUDGET_START_MS) : undefined],
];
const over = budgets.filter(([, v, max]) => max !== undefined && v > max);
const result = {
  ok: !failure && over.length === 0 && exit === 0,
  binary: bin,
  cpus: env.LOAD_CPUS ?? null,
  feeds: FEEDS,
  hosts: HOSTS,
  proxy: PROXY,
  entries: entries.length,
  peak_kib: final.hwm,
  steady_kib: final.rss,
  steady_anon_kib: final.anon,
  steady_file_kib: final.file,
  max_threads: watch.maxThreads(),
  cpu_ms: cpuMs,
  cold_start_ms: app.coldStartMs,
  exit_code: exit,
  large_feeds: Array.from({ length: FEEDS }, (_, n) => n).filter((n) => feedShape(n).large).length,
  origin: origin.stats,
  phases,
  budgets: Object.fromEntries(budgets.map(([k, v, max]) => [k, { value: Number(v.toFixed(1)), max: max ?? null }])),
  error: failure ? String(failure instanceof Error ? failure.message : failure) : null,
};
if (env.LOAD_OUT) writeFileSync(env.LOAD_OUT, `${JSON.stringify(result, null, 2)}\n`);
if (env.GITHUB_STEP_SUMMARY) {
  const rows = phases.map((p) => `| ${p.name} | ${p.ms} | ${mib(p.rss)} | ${mib(p.hwm)} | ${p.threads} | ${p.note} |`);
  const verdicts = budgets
    .filter(([, , max]) => max !== undefined)
    .map(([name, value, max]) => `${value <= (max ?? 0) ? '✅' : '❌'} ${name} **${value.toFixed(1)}** (budget ${max})`);
  const md = [
    `### Load run: ${FEEDS} feeds over ${PROXY}, ${entries.length} entries, cpu ${cpuMs} ms`,
    '',
    verdicts.join(' · '),
    '',
    '| phase | ms | RSS MiB | peak MiB | threads | |',
    '|---|---:|---:|---:|---:|---|',
    ...rows,
    '',
  ];
  appendFileSync(env.GITHUB_STEP_SUMMARY, `${md.join('\n')}\n`);
}

console.log(
  `\npeak ${mib(final.hwm)} MiB · settled ${mib(final.rss)} MiB (anon ${mib(final.anon)}, file ${mib(final.file)}) · ` +
    `threads ≤ ${watch.maxThreads()} · cpu ${cpuMs} ms · cold start ${app.coldStartMs} ms · exit ${exit}`,
);
for (const [name, value, max] of budgets) {
  if (max !== undefined) console.log(`${value <= max ? 'PASS' : 'FAIL'} ${name} ${value.toFixed(1)} (budget ${max})`);
}
if (failure) {
  console.error(`\nrun failed: ${failure instanceof Error ? failure.stack : failure}`);
  console.error(`--- server output (tail) ---\n${app.output().slice(-4000)}`);
}
if (exit !== 0) console.error(`server exited with ${exit}`);
process.exit(result.ok ? 0 : 1);
