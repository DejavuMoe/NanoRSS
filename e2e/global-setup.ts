// What the tests run against: a server of synthetic feeds, and a fresh NanoRSS with an empty data directory of
// its own. The one-time setup token the server prints is handed to the tests in NANORSS_SETUP_TOKEN.
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import http from 'node:http';
import { tmpdir } from 'node:os';
import path from 'node:path';

const FEED_PORT = 8099;
const APP = 'http://localhost:8080';

/** A feed of `count` made-up articles, the newest first, each long enough to scroll. */
function rss(feed: string, title: string, count: number): string {
  const items = Array.from({ length: count }, (_, i) => {
    const body = `<p>Article ${i + 1} of ${title}, first paragraph.</p>${'<p>Synthetic text to give the article some height. </p>'.repeat(40)}`;
    return `<item><title>${title} ${i + 1}</title><link>http://127.0.0.1:${FEED_PORT}/${feed}/${i + 1}</link><guid>${feed}-${i + 1}</guid><pubDate>${new Date(Date.now() - (i + 1) * 3_600_000).toUTCString()}</pubDate><description><![CDATA[${body}]]></description></item>`;
  });
  return `<?xml version="1.0" encoding="UTF-8"?><rss version="2.0"><channel><title>${title}</title><link>http://127.0.0.1:${FEED_PORT}/${feed}/</link><description>Synthetic</description>${items.join('')}</channel></rss>`;
}
const FEEDS: Record<string, [title: string, count: number]> = { a: ['Local First Weekly', 12], b: ['Quiet Tools', 30] };

export default async function globalSetup(): Promise<() => Promise<void>> {
  const feeds = http.createServer((req, res) => {
    const f = /^\/([a-z])\/feed\.xml$/.exec(req.url ?? '')?.[1];
    const feed = f ? FEEDS[f] : undefined;
    if (!f || !feed) {
      res.writeHead(404).end();
      return;
    }
    res.writeHead(200, { 'Content-Type': 'application/rss+xml; charset=utf-8' }).end(rss(f, ...feed));
  });
  await new Promise<void>((ok) => feeds.listen(FEED_PORT, '127.0.0.1', ok));

  const dir = mkdtempSync(path.join(tmpdir(), 'nanorss-e2e-'));
  const bin = process.env.NANORSS_BIN ?? path.resolve(import.meta.dirname, '../target/debug/nanorss');
  const app = spawn(bin, ['serve'], {
    env: {
      ...process.env,
      NANORSS_DATA_DIR: dir,
      NANORSS_BASE_URL: APP,
      NANORSS_LISTEN: '127.0.0.1:8080',
      // the feeds above are on this machine, which the fetcher refuses unless told otherwise
      NANORSS_FETCH_ALLOW_CIDRS: '127.0.0.0/8',
      NANORSS_FETCH_ALLOW_PORTS: `80,443,${FEED_PORT}`,
    },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  const stop = async (): Promise<void> => {
    app.kill();
    feeds.close();
    rmSync(dir, { recursive: true, force: true });
  };

  let log = '';
  try {
    process.env.NANORSS_SETUP_TOKEN = await new Promise<string>((ok, fail) => {
      const read = (chunk: Buffer): void => {
        log += chunk.toString();
        const token = /setup_token["=: ]+([A-Za-z0-9_-]{8,})/.exec(log)?.[1];
        if (token) ok(token);
      };
      app.stdout.on('data', read);
      app.stderr.on('data', read);
      app.once('error', fail);
      app.once('exit', (code) => fail(new Error(`nanorss exited with ${code}`)));
      setTimeout(() => fail(new Error('no setup token after 30 s')), 30_000);
    });
    // it prints the token before it listens
    for (let i = 0; ; i++) {
      const up = await fetch(`${APP}/healthz`).then((r) => r.ok, () => false);
      if (up) break;
      if (i === 100) throw new Error('the server did not start listening');
      await new Promise((r) => setTimeout(r, 100));
    }
  } catch (e) {
    await stop();
    throw new Error(`${e instanceof Error ? e.message : e}\n--- server output ---\n${log}`);
  }
  return stop;
}
