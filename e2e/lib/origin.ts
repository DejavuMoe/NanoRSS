// A made-up web for the browser tests and the load run, all on loopback: feeds in RSS, Atom and JSON Feed, the
// sites they belong to, favicons and article pages, plus a SOCKS5 proxy. Deterministic: a feed index and a round
// always give the same bytes, so two runs can be compared. Nothing here reaches the internet.
import { createHash } from 'node:crypto';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import net from 'node:net';
import zlib from 'node:zlib';

/** mulberry32: a small seeded PRNG, so content is the same on every run. */
function random(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const WORDS = (
  'local first sync conflict replica storage engine query index cache latency throughput design system token ' +
  'layout reader feed article draft review release patch commit branch merge network proxy schedule budget ' +
  '编辑 同步 存储 索引 缓存 延迟 设计 发布 订阅 阅读 文章 草稿 网络 代理 预算'
).split(' ');

function words(r: () => number, n: number): string {
  return Array.from({ length: n }, () => WORDS[Math.floor(r() * WORDS.length)]).join(' ');
}

function paragraph(r: () => number, base: string): string {
  const link = r() < 0.3 ? ` <a href="${base}ref/${Math.floor(r() * 1000)}">${words(r, 3)}</a>` : '';
  const code = r() < 0.2 ? ` <code>${words(r, 2)}</code>` : '';
  return `<p>${words(r, 40 + Math.floor(r() * 50))}${link}${code}.</p>`;
}

const escapeXml = (s: string): string =>
  s.replace(/[<>&"']/g, (c) => ({ '<': '&lt;', '>': '&gt;', '&': '&amp;', '"': '&quot;', "'": '&apos;' })[c] ?? c);

type Format = 'rss' | 'atom' | 'json';
type Encoding = 'gzip' | 'identity';

interface FeedShape {
  index: number;
  title: string;
  format: Format;
  /** Articles in the document. */
  items: number;
  /** An archive of long articles (5 % of feeds): a body of a few MiB. */
  large: boolean;
  /** How the origin compresses this feed's responses when the client accepts it. */
  encoding: Encoding;
  /**
   * Article pages of about 1 MiB the way heavy sites make them: an inline JSON data blob, hundreds of inline SVG
   * icons and a big stylesheet around an ordinary article with a long comment thread.
   */
  largePages: boolean;
}

export function feedShape(n: number): FeedShape {
  const r = random(1000 + n);
  const large = n % 20 === 7;
  return {
    index: n,
    title: `Synthetic ${n} · ${words(r, 2)}`,
    format: n % 10 === 3 ? 'json' : n % 5 === 1 ? 'atom' : 'rss',
    items: large ? 150 : 8 + Math.floor(r() * 43),
    large,
    // NanoRSS never asks for brotli (reqwest's `brotli` feature is off), so gzip and plain are what it can get
    encoding: n % 2 === 0 || n % 4 === 1 ? 'gzip' : 'identity',
    largePages: n % 10 === 3,
  };
}

/** Feeds that publish something new in `round` (about a third per round). */
const changes = (n: number, round: number): boolean => round > 0 && (n + round) % 3 === 0;

const HOUR = 3_600_000;
const FIXED = { a: ['Local First Weekly', 12], long: ['Long Reads', 1] } as const;
export type FixedKey = keyof typeof FIXED;

/** What the made-up translation service does with a request: a failure, or an answer after `delay` ms. */
export interface Reply {
  delay?: number;
  status?: number;
  retryAfter?: number;
}
const PNG = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=',
  'base64',
);

export interface OriginStats {
  feeds: number;
  notModified: number;
  pages: number;
  sites: number;
  icons: number;
  bytes: number;
}

export interface Origin {
  port: number;
  url: string;
  /**
   * Address of a small fixed feed for the browser tests: `a` (Local First Weekly, 12 articles) or `long` (one article
   * of 100 numbered paragraphs, about 30,000 characters).
   */
  fixed(key: FixedKey): string;
  /**
   * The OpenAI-compatible service at `${url}/v1`: how many requests it got since `reply` was set, and what it does
   * with the n-th (from 1). It answers with every string marked 译 and made longer.
   */
  translator: { calls: number; reply: (n: number) => Reply };
  /** OPML of feeds 0..count-1 in `folders` folders (every tenth feed without one). */
  opml(count: number, folders: number): string;
  /** Start the next round: about a third of the feeds publish a new article. */
  nextRound(): void;
  stats: OriginStats;
  close(): Promise<void>;
}

export interface OriginOptions {
  /**
   * Spread the numbered feeds over this many hosts, 127.0.1.1 and up (Linux answers on all of 127/8), as real feeds
   * are: NanoRSS fetches at most two at a time from one host. Default 1: everything on 127.0.0.1.
   */
  hosts?: number;
}

export async function startOrigin(options: OriginOptions = {}): Promise<Origin> {
  const hosts = Math.max(1, options.hosts ?? 1);
  const started = Date.now();
  let round = 0;
  const stats: OriginStats = { feeds: 0, notModified: 0, pages: 0, sites: 0, icons: 0, bytes: 0 };
  const cache = new Map<string, { body: Buffer; used: Encoding; etag: string }>();
  let url = '';
  let port = 0;
  /** Scheme, host and port that feed `n` and its site are on. */
  const base = (n: number): string => (hosts > 1 ? `http://127.0.1.${1 + (n % hosts)}:${port}` : url);

  /** How many new articles feed `n` has published by the current round. */
  const published = (n: number): number => {
    let k = 0;
    for (let r = 1; r <= round; r++) if (changes(n, r)) k++;
    return k;
  };

  const site = (n: number): string => `${base(n)}/site/${n}/`;

  function itemHtml(n: number, k: number, shape: FeedShape): string {
    const r = random(n * 100_003 + k);
    const long = shape.large || r() < 0.05;
    const paras = long ? 15 + Math.floor(r() * 35) : 1 + Math.floor(r() * 9);
    let html = '';
    for (let p = 0; p < paras; p++) {
      html += paragraph(r, site(n));
      if (p % 4 === 1) html += `<p><img src="${base(n)}/img/${n}-${k}-${p}.png" width="640" height="360" alt="${words(r, 2)}"></p>`;
      if (p % 6 === 2) html += `<pre><code>fn main() {\n    println!("${words(r, 3)}");\n}</code></pre>`;
      if (p % 7 === 3) html += `<ul><li>${words(r, 6)}</li><li>${words(r, 8)}</li><li>${words(r, 5)}</li></ul>`;
    }
    // what the sanitizer has to take out
    if (k % 5 === 0) {
      html += `<script>alert(${k})</script><iframe src="${base(n)}/x"></iframe><p style="color:red" onclick="x()">${words(r, 4)}</p>`;
    }
    return html;
  }

  function feedDocument(n: number): string {
    const shape = feedShape(n);
    const newest = published(n) + shape.items - 1;
    const epoch = started - (shape.items + 2) * 3 * HOUR;
    const items = Array.from({ length: shape.items }, (_, j) => {
      const k = newest - j;
      return { k, title: `${shape.title} #${k}`, link: `${site(n)}post/${k}`, date: new Date(epoch + k * 3 * HOUR) };
    });
    if (shape.format === 'json') {
      return JSON.stringify({
        version: 'https://jsonfeed.org/version/1.1',
        title: shape.title,
        home_page_url: site(n),
        feed_url: `${base(n)}/feed/${n}`,
        items: items.map((i) => ({
          id: `feed-${n}-${i.k}`,
          url: i.link,
          title: i.title,
          content_html: itemHtml(n, i.k, shape),
          date_published: i.date.toISOString(),
        })),
      });
    }
    if (shape.format === 'atom') {
      const entries = items.map(
        (i) =>
          `<entry><title>${escapeXml(i.title)}</title><link href="${i.link}"/><id>urn:nanorss-load:${n}:${i.k}</id>` +
          `<updated>${i.date.toISOString()}</updated><content type="html">${escapeXml(itemHtml(n, i.k, shape))}</content></entry>`,
      );
      return (
        `<?xml version="1.0" encoding="utf-8"?><feed xmlns="http://www.w3.org/2005/Atom"><title>${escapeXml(shape.title)}</title>` +
        `<link href="${site(n)}"/><id>urn:nanorss-load:${n}</id><updated>${items[0].date.toISOString()}</updated>${entries.join('')}</feed>`
      );
    }
    const entries = items.map(
      (i) =>
        `<item><title>${escapeXml(i.title)}</title><link>${i.link}</link><guid isPermaLink="false">feed-${n}-${i.k}</guid>` +
        `<pubDate>${i.date.toUTCString()}</pubDate><description><![CDATA[${itemHtml(n, i.k, shape)}]]></description></item>`,
    );
    return (
      `<?xml version="1.0" encoding="UTF-8"?><rss version="2.0"><channel><title>${escapeXml(shape.title)}</title>` +
      `<link>${site(n)}</link><description>Synthetic feed ${n}</description>${entries.join('')}</channel></rss>`
    );
  }

  function articlePage(n: number, k: number): string {
    const shape = feedShape(n);
    const r = random(n * 7919 + k);
    const nav = Array.from({ length: 30 }, (_, i) => `<li><a href="${site(n)}c/${i}">${words(r, 2)}</a></li>`).join('');
    const body = Array.from({ length: shape.largePages ? 40 : 8 + Math.floor(r() * 25) }, () =>
      paragraph(r, site(n)),
    ).join('');
    const comments = Array.from(
      { length: shape.largePages ? 200 : 15 },
      (_, i) => `<div class="comment"><span class="who">user${i}</span><p>${words(r, 12)}</p></div>`,
    ).join('');
    const heavy = shape.largePages
      ? `<script id="__DATA__" type="application/json">${JSON.stringify({ props: Array.from({ length: 3000 }, (_, i) => ({ id: i, text: words(r, 20) })) })}</script>` +
        `<style>${'.c{display:flex;gap:4px}'.repeat(4000)}</style>` +
        Array.from({ length: 300 }, () => `<svg viewBox="0 0 24 24" width="24" height="24"><path d="${'M12 2 L22 22 L2 22 Z '.repeat(20)}"/></svg>`).join('')
      : '';
    return (
      `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>${escapeXml(`${shape.title} #${k}`)}</title>` +
      `<style>${'.x{color:#333;margin:0 auto}'.repeat(150)}</style><script>${'var a=[1,2,3];'.repeat(400)}</script></head>` +
      `<body>${heavy}<header><nav><ul>${nav}</ul></nav></header><main><article><h1>${escapeXml(`${shape.title} #${k}`)}</h1>` +
      `${itemHtml(n, k, shape)}${body}</article></main><aside><h2>Related</h2><ul>${nav}</ul></aside>` +
      `<section id="comments">${comments}</section><footer>${words(r, 20)}</footer></body></html>`
    );
  }

  /** The browser tests' feeds: `count` articles, the newest first, each long enough to scroll. */
  function fixedFeed(key: FixedKey): string {
    const [title, count] = FIXED[key];
    const r = random(65);
    const long = (): string => Array.from({ length: 100 }, (_, i) => `<p>¶${i + 1} ${words(r, 45)}.</p>`).join('');
    const items = Array.from({ length: count }, (_, i) => {
      const body = key === 'long' ? long() : `<p>Article ${i + 1} of ${title}, first paragraph.</p>${'<p>Synthetic text to give the article some height. </p>'.repeat(40)}`;
      return (
        `<item><title>${title} ${i + 1}</title><link>${url}/fixed/${key}/${i + 1}</link><guid>${key}-${i + 1}</guid>` +
        `<pubDate>${new Date(started - (i + 1) * HOUR).toUTCString()}</pubDate><description><![CDATA[${body}]]></description></item>`
      );
    });
    return `<?xml version="1.0" encoding="UTF-8"?><rss version="2.0"><channel><title>${title}</title><link>${url}/fixed/${key}/</link><description>Synthetic</description>${items.join('')}</channel></rss>`;
  }

  function sitePage(n: number): string {
    // every third site declares no icon: NanoRSS falls back to /favicon.ico
    const icon = n % 3 === 0 ? '' : `<link rel="icon" href="/site/${n}/icon.png">`;
    return `<!doctype html><html><head><meta charset="utf-8"><title>Site ${n}</title>${icon}</head><body><h1>Site ${n}</h1></body></html>`;
  }

  function encode(body: Buffer, shape: Encoding, accept: string): [Buffer, Encoding] {
    if (shape !== 'identity' && /\bgzip\b/.test(accept)) return [zlib.gzipSync(body, { level: 6 }), 'gzip'];
    return [body, 'identity'];
  }

  const translator: Origin['translator'] = { calls: 0, reply: () => ({}) };
  function translate(req: http.IncomingMessage, res: http.ServerResponse): void {
    const { delay = 0, status = 200, retryAfter } = translator.reply(++translator.calls);
    let body = '';
    req.on('data', (c: Buffer) => (body += c.toString('latin1')));
    req.on('end', () => {
      const { messages } = JSON.parse(Buffer.from(body, 'latin1').toString()) as { messages: { content: string }[] };
      const { strings } = JSON.parse(messages[1].content) as { strings: string[] };
      const content = JSON.stringify(strings.map((s) => `译 ${s} ${'译文比原文长。'.repeat(8)}`));
      const headers: http.OutgoingHttpHeaders = { 'Content-Type': 'application/json' };
      if (retryAfter != null) headers['Retry-After'] = retryAfter;
      setTimeout(() => {
        res
          .writeHead(status, headers)
          .end(JSON.stringify(status === 200 ? { choices: [{ message: { content }, finish_reason: 'stop' }] } : { error: { message: 'made up' } }));
      }, delay);
    });
  }

  const handle = (req: http.IncomingMessage, res: http.ServerResponse): void => {
    const path = (req.url ?? '/').split('?')[0];
    const accept = String(req.headers['accept-encoding'] ?? '');
    let m: RegExpExecArray | null;
    if (req.method === 'POST' && path === '/v1/chat/completions') {
      translate(req, res);
      return;
    }
    if ((m = /^\/fixed\/(a|long)\/feed\.xml$/.exec(path))) {
      res.writeHead(200, { 'Content-Type': 'application/rss+xml; charset=utf-8' }).end(fixedFeed(m[1] as FixedKey));
      return;
    }
    let type = 'text/html; charset=utf-8';
    let make: (() => string | Buffer) | null = null;
    let enc: Encoding = 'identity';
    let kind: keyof OriginStats | null = null;
    if ((m = /^\/feed\/(\d+)$/.exec(path))) {
      const n = Number(m[1]);
      const shape = feedShape(n);
      type = { rss: 'application/rss+xml', atom: 'application/atom+xml', json: 'application/feed+json' }[shape.format];
      type += '; charset=utf-8';
      enc = shape.encoding;
      kind = 'feeds';
      make = () => feedDocument(n);
    } else if ((m = /^\/site\/(\d+)\/post\/(\d+)$/.exec(path))) {
      const [n, k] = [Number(m[1]), Number(m[2])];
      enc = feedShape(n).encoding;
      kind = 'pages';
      make = () => articlePage(n, k);
    } else if ((m = /^\/site\/(\d+)\/$/.exec(path))) {
      const n = Number(m[1]);
      kind = 'sites';
      make = () => sitePage(n);
    } else if (/^\/site\/\d+\/icon\.png$|^\/favicon\.ico$|^\/img\//.test(path)) {
      type = 'image/png';
      kind = path.startsWith('/img/') ? null : 'icons';
      make = () => PNG;
    }
    if (!make) {
      res.writeHead(404).end();
      return;
    }
    const key = `${round}|${path}|${enc}|${accept}`;
    let hit = cache.get(key);
    if (!hit) {
      const raw = make();
      const [body, used] = encode(Buffer.isBuffer(raw) ? raw : Buffer.from(raw), enc, accept);
      hit = { body, used, etag: `"${createHash('sha1').update(raw).digest('hex').slice(0, 16)}"` };
      cache.set(key, hit);
    }
    if (kind) stats[kind]++;
    if (req.headers['if-none-match'] === hit.etag) {
      stats.notModified++;
      res.writeHead(304, { ETag: hit.etag }).end();
      return;
    }
    stats.bytes += hit.body.length;
    const headers: http.OutgoingHttpHeaders = { 'Content-Type': type, 'Content-Length': hit.body.length, ETag: hit.etag };
    if (hit.used !== 'identity') headers['Content-Encoding'] = hit.used;
    res.writeHead(200, { ...headers, Vary: 'Accept-Encoding' }).end(hit.body);
  };
  const listen = (host: string, on: number): Promise<http.Server> =>
    new Promise((ok, fail) => {
      const server = http.createServer(handle).once('error', fail);
      server.listen(on, host, () => ok(server));
    });
  const servers = [await listen('127.0.0.1', 0)];
  port = (servers[0].address() as AddressInfo).port;
  url = `http://127.0.0.1:${port}`;
  if (hosts > 1) for (let h = 1; h <= hosts; h++) servers.push(await listen(`127.0.1.${h}`, port));

  return {
    port,
    url,
    stats,
    translator,
    fixed: (key) => `${url}/fixed/${key}/feed.xml`,
    opml(count, folders) {
      const outline = (n: number): string =>
        `<outline type="rss" text="${escapeXml(feedShape(n).title)}" xmlUrl="${base(n)}/feed/${n}" htmlUrl="${site(n)}"/>`;
      const all = Array.from({ length: count }, (_, n) => n);
      const groups = Array.from({ length: folders }, (_, f) => {
        const members = all.filter((n) => n % 10 !== 9 && n % folders === f).map(outline).join('');
        return `<outline text="Folder ${f + 1}">${members}</outline>`;
      });
      const loose = all.filter((n) => n % 10 === 9).map(outline).join('');
      return `<?xml version="1.0" encoding="UTF-8"?><opml version="2.0"><head><title>load</title></head><body>${groups.join('')}${loose}</body></opml>`;
    },
    nextRound() {
      round++;
      cache.clear();
    },
    close: async () => {
      await Promise.all(servers.map((s) => new Promise<void>((ok) => s.close(() => ok()))));
    },
  };
}

export interface Socks5 {
  host: string;
  port: number;
  /** Connections the proxy has opened to targets. */
  connections: number;
  close(): Promise<void>;
}

/**
 * A SOCKS5 proxy without authentication that only does CONNECT: IPv4, IPv6 and host names (socks5h). It listens on
 * 127.0.0.2 by default: NanoRSS refuses to fetch the proxy's own host through it, and the origin is on 127.0.0.1.
 */
export async function startSocks5(host = '127.0.0.2'): Promise<Socks5> {
  const sockets = new Set<net.Socket>();
  const state: Socks5 = { host, port: 0, connections: 0, close: async () => {} };
  const server = net.createServer((client) => {
    sockets.add(client);
    client.on('close', () => sockets.delete(client));
    client.on('error', () => {});
    let buf = Buffer.alloc(0);
    let greeted = false;
    const onData = (chunk: Buffer): void => {
      buf = Buffer.concat([buf, chunk]);
      if (!greeted) {
        if (buf.length < 2 || buf.length < 2 + buf[1]) return;
        if (buf[0] !== 5) return void client.destroy();
        buf = buf.subarray(2 + buf[1]);
        client.write(Buffer.from([5, 0]));
        greeted = true;
      }
      if (buf.length < 5) return;
      const atyp = buf[3];
      const len = atyp === 1 ? 4 : atyp === 4 ? 16 : atyp === 3 ? 1 + buf[4] : -1;
      if (buf[0] !== 5 || buf[1] !== 1 || len < 0) return void client.destroy();
      if (buf.length < 4 + len + 2) return;
      const host =
        atyp === 1
          ? [...buf.subarray(4, 8)].join('.')
          : atyp === 3
            ? buf.subarray(5, 5 + buf[4]).toString()
            : Array.from({ length: 8 }, (_, i) => buf.readUInt16BE(4 + i * 2).toString(16)).join(':');
      const port = buf.readUInt16BE(4 + len);
      const rest = buf.subarray(4 + len + 2);
      client.off('data', onData);
      client.pause();
      let connected = false;
      const upstream = net.connect(port, host, () => {
        connected = true;
        state.connections++;
        client.write(Buffer.from([5, 0, 0, 1, 0, 0, 0, 0, 0, 0]));
        if (rest.length) upstream.write(rest);
        client.pipe(upstream);
        upstream.pipe(client);
        client.resume();
      });
      sockets.add(upstream);
      upstream.on('close', () => sockets.delete(upstream));
      upstream.on('error', () => (connected ? client.destroy() : client.end(Buffer.from([5, 5, 0, 1, 0, 0, 0, 0, 0, 0]))));
      client.on('close', () => upstream.destroy());
    };
    client.on('data', onData);
  });
  await new Promise<void>((ok) => server.listen(0, host, ok));
  state.port = (server.address() as AddressInfo).port;
  state.close = () =>
    new Promise<void>((ok) => {
      for (const s of sockets) s.destroy();
      server.close(() => ok());
    });
  return state;
}
