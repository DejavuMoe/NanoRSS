// Global setup for the baseline capture: a server of synthetic feeds and a fresh NanoRSS with an empty data
// directory. Same shape as e2e/global-setup.ts; the feeds here are the prototype's fixtures (demo and worst case).
// Nothing leaves the machine. Linux only (runs in the WSL build mirror).
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import http from 'node:http';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { FEEDS, rss } from './fixtures';

export const FEED_PORT = 8099;
const APP = 'http://localhost:8080';

export default async function globalSetup(): Promise<() => Promise<void>> {
  const feeds = http.createServer((req, res) => {
    const id = /^\/f\/([a-z0-9-]+)\.xml$/.exec(req.url ?? '')?.[1];
    const feed = id ? FEEDS[id] : undefined;
    if (!feed) {
      res.writeHead(404).end();
      return;
    }
    if (feed.status && feed.status !== 200) {
      res.writeHead(feed.status, { 'Content-Type': 'text/plain' }).end('unavailable');
      return;
    }
    res.writeHead(200, { 'Content-Type': 'application/rss+xml; charset=utf-8' }).end(rss(id!, feed, FEED_PORT));
  });
  await new Promise<void>((ok) => feeds.listen(FEED_PORT, '127.0.0.1', ok));

  const dir = mkdtempSync(path.join(tmpdir(), 'nanorss-capture-'));
  const bin = process.env.NANORSS_BIN ?? path.resolve(import.meta.dirname, '../../../target/debug/nanorss');
  const app = spawn(bin, ['serve'], {
    env: {
      ...process.env,
      NANORSS_DATA_DIR: dir,
      NANORSS_BASE_URL: APP,
      NANORSS_LISTEN: '127.0.0.1:8080',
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
        log += chunk.toString().replace(/\x1b\[[0-9;]*m/g, '');
        const token = /setup_token["=: ]+([A-Za-z0-9_-]{8,})/.exec(log)?.[1];
        if (token) ok(token);
      };
      app.stdout.on('data', read);
      app.stderr.on('data', read);
      app.once('error', fail);
      app.once('exit', (code) => fail(new Error(`nanorss exited with ${code}`)));
      setTimeout(() => fail(new Error('no setup token after 30 s')), 30_000);
    });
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
