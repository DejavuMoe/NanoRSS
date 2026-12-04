// Walks the running product through every state the baseline prototype shows and records each one: the rendered
// DOM (for the prototype pages) and screenshots in light and dark (for the side-by-side comparison with the
// prototype). Slow and failing answers are made with page.route; the data are the synthetic fixtures.
// One page, one instance, in order: each step builds on the one before.
import { mkdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { expect, test, type Page, type Route } from '@playwright/test';
import { FEEDS } from './fixtures';

const OUT = path.join(import.meta.dirname, 'out');
const FEED = (id: string): string => `http://127.0.0.1:8099/f/${id}.xml`;
const USER = 'reader';
const PASSWORD = 'quiet-harbor-lantern-42';
const DESKTOP = { width: 1360, height: 820 };
const PHONE = { width: 390, height: 844 };
const ONLY = process.env.CAPTURE_ONLY ? new RegExp(process.env.CAPTURE_ONLY) : null;

test.describe.configure({ mode: 'serial' });

let page: Page;
let order = 0;
const errors: string[] = [];

test.beforeAll(async ({ browser }) => {
  page = await browser.newPage({ viewport: DESKTOP });
  page.on('pageerror', (e) => errors.push(e.message));
  mkdirSync(path.join(OUT, 'states'), { recursive: true });
});
test.afterAll(async () => {
  writeFileSync(path.join(OUT, 'errors.json'), JSON.stringify(errors, null, 2));
  await page.close();
});

/** Let the page settle: no skeleton in flight, fonts loaded, transitions over. */
async function settle(loading = false): Promise<void> {
  if (!loading) await expect(page.locator('.skeleton:visible')).toHaveCount(0, { timeout: 10_000 }).catch(() => undefined);
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(450);
}

/** Record the current state: its DOM (form values written into attributes) and four screenshots. */
async function snap(name: string, o: { loading?: boolean; phone?: boolean; whole?: boolean } = {}): Promise<void> {
  order++;
  if (ONLY && !ONLY.test(name)) return;
  await settle(o.loading);
  const s = await page.evaluate((whole) => {
    const root = document.getElementById('app') ?? document.body;
    const live = root.querySelectorAll('input, textarea, select, option');
    const copy = root.cloneNode(true) as HTMLElement;
    const dead = copy.querySelectorAll('input, textarea, select, option');
    live.forEach((el, i) => {
      const c = dead[i]!;
      if (el instanceof HTMLInputElement) {
        if (el.type === 'checkbox' || el.type === 'radio') c.toggleAttribute('checked', el.checked);
        else if (el.type !== 'file' && el.type !== 'password') c.setAttribute('value', el.value);
        else if (el.type === 'password' && el.value) c.setAttribute('value', el.value.replace(/./g, 'x'));
      } else if (el instanceof HTMLTextAreaElement) c.textContent = el.value;
      else if (el instanceof HTMLOptionElement) c.toggleAttribute('selected', el.selected);
    });
    return {
      html: copy.innerHTML,
      title: document.title,
      route: location.pathname + location.search,
      theme: document.documentElement.dataset.theme ?? null,
      scroll: { page: Math.round(scrollY), panes: [...document.querySelectorAll('.pane__scroll')].map((el) => Math.round(el.scrollTop)) },
      document: whole ? document.documentElement.outerHTML : null,
    };
  }, !!o.whole);
  writeFileSync(path.join(OUT, 'states', `${name}.json`), JSON.stringify({ name, order, viewport: o.phone ? 'phone' : 'desktop', ...s }, null, 1));
  for (const theme of ['light', 'dark'] as const) {
    await page.evaluate((t) => (document.documentElement.dataset.theme = t), theme);
    await page.waitForTimeout(120);
    const dir = path.join(OUT, 'shots', `${o.phone ? 'phone' : 'desktop'}-${theme}`);
    mkdirSync(dir, { recursive: true });
    await page.screenshot({ path: path.join(dir, `${name}.png`), animations: 'disabled', caret: 'hide' });
  }
  await page.evaluate((t) => {
    if (t) document.documentElement.dataset.theme = t;
    else delete document.documentElement.dataset.theme;
  }, s.theme);
}

/** Navigate inside the SPA without reloading it (a reload drops in-memory state). */
async function go(to: string): Promise<void> {
  await page.evaluate((u) => {
    history.pushState(null, '', u);
    dispatchEvent(new PopStateEvent('popstate'));
  }, to);
  await page.waitForTimeout(250);
}

/** Hold every matching request until release() is called: the loading state stays on screen. */
async function hold(pattern: string | RegExp): Promise<() => Promise<void>> {
  let open!: () => void;
  const gate = new Promise<void>((r) => (open = r));
  const handler = async (route: Route): Promise<void> => {
    await gate;
    await route.continue().catch(() => undefined);
  };
  await page.route(pattern, handler);
  return async () => {
    open();
    await page.unroute(pattern, handler);
  };
}
/** Answer matching requests with an error of the API's shape. */
async function fail(pattern: string | RegExp, status = 500, code = 'internal', message = 'internal error'): Promise<() => Promise<void>> {
  const handler = (route: Route): Promise<void> =>
    status === 0
      ? route.abort('internetdisconnected')
      : route.fulfill({ status, contentType: 'application/json', body: JSON.stringify({ error: { code, message } }), headers: status === 429 ? { 'Retry-After': '42' } : {} });
  await page.route(pattern, handler);
  return () => page.unroute(pattern, handler);
}
/** Rewrite the JSON of matching GET answers. */
async function patch(pattern: string | RegExp, fn: (j: any) => any): Promise<() => Promise<void>> {
  const handler = async (route: Route): Promise<void> => {
    if (route.request().method() !== 'GET') return route.continue();
    const res = await route.fetch();
    await route.fulfill({ response: res, json: fn(await res.json()) });
  };
  await page.route(pattern, handler);
  return () => page.unroute(pattern, handler);
}

let csrf = '';
async function call(method: string, url: string, data?: unknown): Promise<any> {
  const res = await page.request.fetch(`/api/v1${url}`, {
    method,
    data: data === undefined ? undefined : JSON.stringify(data),
    headers: { 'Content-Type': 'application/json', 'X-CSRF-Token': csrf, Origin: 'http://localhost:8080' },
  });
  if (!res.ok()) throw new Error(`${method} ${url}: ${res.status()} ${await res.text()}`);
  return res.status() === 204 ? null : res.json();
}
async function readCsrf(): Promise<void> {
  const st = await (await page.request.get('/api/v1/auth/state')).json();
  csrf = st.csrf_token;
}
async function reload(to: string): Promise<void> {
  await page.goto(to);
  await settle();
}

// ---------------------------------------------------------------- setup and sign-in

test('setup', async () => {
  await page.goto('/');
  await expect(page.locator('#s-token')).toBeVisible();
  await snap('setup-ready');
  await page.locator('#s-token').fill('not-the-token');
  await page.locator('#s-user').fill(USER);
  await page.locator('#s-pass').fill(PASSWORD);
  await page.getByRole('button', { name: '创建账户' }).click();
  await page.waitForTimeout(600);
  await snap('setup-error-token');
  await page.locator('#s-token').fill(process.env.NANORSS_SETUP_TOKEN ?? '');
  await page.locator('#s-pass').fill('short');
  await page.getByRole('button', { name: '创建账户' }).click();
  await page.waitForTimeout(600);
  await snap('setup-error-password');
  await page.locator('#s-pass').fill(PASSWORD);
  await page.getByRole('button', { name: '创建账户' }).click();
  await expect(page.locator('.reader')).toBeVisible();
  await readCsrf();
});

// ---------------------------------------------------------------- a new account: nothing yet

test('empty account', async () => {
  await settle();
  await snap('reader-empty-nofeeds');
  await page.setViewportSize(PHONE);
  await snap('reader-empty-nofeeds-phone', { phone: true });
  await page.setViewportSize(DESKTOP);
  await go('/settings/feeds');
  await snap('settings-feeds-empty');
  await go('/settings/folders');
  await snap('settings-folders-empty');
  await go('/settings/proxies');
  await snap('settings-proxies-empty');
  await go('/settings/public');
  await snap('settings-public-empty');
  await go('/unread');
});

test('add dialog', async () => {
  await page.locator('.empty .btn--primary').click();
  await expect(page.locator('dialog[open]')).toBeVisible();
  await snap('dialog-add-ready');
  await page.locator('#add-url').fill('http://127.0.0.1:8099/missing');
  await page.locator('#add-url').press('Enter');
  await page.waitForTimeout(1200);
  await snap('dialog-add-error');
  await page.locator('#add-url').fill('someone/some-repo');
  await page.waitForTimeout(300);
  await snap('dialog-add-github');
  const release = await hold('**/api/v1/feeds/discover');
  await page.locator('#add-url').fill(FEED('localfirst'));
  await page.locator('#add-url').press('Enter');
  await snap('dialog-add-searching', { loading: true });
  await release();
  await expect(page.locator('dialog[open] .choice--only')).toHaveCount(1);
  await snap('dialog-add-found');
  await page.locator('dialog[open] .dialog__foot .btn--primary').click();
  await expect(page.locator('dialog[open]')).toHaveCount(0);
});

// ---------------------------------------------------------------- seed the demo and worst-case data

test('seed', async () => {
  const tech = await call('POST', '/folders', { name: '技术' });
  const design = await call('POST', '/folders', { name: '设计与排版' });
  await call('POST', '/folders', { name: '播客' });
  await call('POST', '/folders', { name: '一个名字很长的文件夹，用来看看侧栏和表格在名字放不下时怎么办' });
  const px = await call('POST', '/proxies', { name: 'WARP 出口', scheme: 'socks5', host: '127.0.0.1', port: 40000 });
  await call('POST', '/proxies', { name: '办公室 HTTP', scheme: 'http', host: '10.0.0.8', port: 3128, username: 'reader', password: 'not-a-real-secret' });
  const feeds = await call('GET', '/feeds');
  const lf = feeds.find((f: any) => f.url.includes('localfirst'));
  await call('PATCH', `/feeds/${lf.id}`, { folder_id: tech.id });
  const add = async (id: string, folder: number | null, extra: Record<string, unknown> = {}) => {
    return call('POST', '/feeds', { url: FEED(id), folder_id: folder, ...extra });
  };
  await add('quiet', tech.id);
  void px;
  await add('type', design.id);
  await add('radio', null);
  await add('longname', null);
  await call('PATCH', '/settings', {}).catch(() => undefined);
  await page.waitForTimeout(1500);
  const all = await call('GET', '/feeds');
  expect(all.length).toBeGreaterThanOrEqual(5);
});

/** Feeds that cannot exist for real in a capture (failing, paused, GitHub) are made by rewriting the list. */
async function withProblemFeeds(): Promise<() => Promise<void>> {
  const now = Math.floor(Date.now() / 1000);
  return patch('**/api/v1/feeds', (list: any[]) => {
    const base = list.find((f) => f.url.includes('quiet')) ?? list[0];
    const make = (id: number, over: Record<string, unknown>) => ({ ...base, id, icon: null, user_title: null, ...over });
    return [
      ...list,
      make(9001, { title: '会失败的源', source_title: '会失败的源', url: FEED('failing'), site_url: null, folder_id: null, proxy_mode: 'inherit', proxy_id: null, error_count: 3, last_error: 'HTTP 500 Internal Server Error', last_success_at: now - 86_400 * 2 }),
      make(9002, { title: 'Forbidden Source', source_title: 'Forbidden Source', url: FEED('forbidden'), site_url: null, folder_id: null, proxy_mode: 'inherit', proxy_id: null, enabled: false, error_count: 12, last_error: 'HTTP 403 Forbidden', paused_reason: 'paused after 12 consecutive failures', last_success_at: now - 86_400 * 20 }),
      make(9003, { kind: 'github', title: 'someone/some-tool · Releases', source_title: 'someone/some-tool · Releases', url: 'https://github.com/someone/some-tool/releases', site_url: 'https://github.com/someone/some-tool', folder_id: null, proxy_mode: 'inherit', proxy_id: null, github: { owner: 'someone', name: 'some-tool', kind: 'releases', branch: null, private: false } }),
    ];
  });
}

// ---------------------------------------------------------------- reader

test('reader', async () => {
  await reload('/unread');
  await snap('reader-unread');
  await page.locator('.entry__link').first().click();
  await expect(page.locator('.article__title')).toBeVisible();
  await snap('reader-article');
  // the article pane's own states
  let release = await hold('**/api/v1/entries/*');
  await page.locator('.entry__link').nth(2).click();
  await snap('reader-article-loading', { loading: true });
  await release();
  await settle();
  let undo = await fail(/\/api\/v1\/entries\/\d+$/);
  await page.locator('.entry__link').nth(3).click();
  await page.waitForTimeout(800);
  await snap('reader-article-error');
  await undo();
  await page.locator('.entry__link').nth(1).click();
  await settle();
  // full text: the fixture server has no article page, so the fetch fails
  const ft = page.locator('.artbar [data-tip-key="d"]').first();
  if (await ft.count()) {
    await ft.click();
    await page.waitForTimeout(1500);
    await snap('reader-article-fulltext-failed');
  }
  await page.keyboard.press('Escape');
  await page.locator('.entry__link').first().click();
  await settle();
  await page.locator('.artbar button[aria-label*="专注"], .artbar [data-tip-key="z"]').first().click().catch(() => undefined);
  await snap('reader-zen');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await settle();

  // list states
  release = await hold(/\/api\/v1\/entries\?/);
  await go('/all');
  await snap('reader-list-loading', { loading: true });
  await release();
  await settle();
  await snap('reader-all');
  await page.locator('.pane--list .pane__scroll').evaluate((el) => (el.scrollTop = el.scrollHeight));
  await page.waitForTimeout(1500);
  await page.locator('.pane--list .pane__scroll').evaluate((el) => (el.scrollTop = el.scrollHeight));
  await page.waitForTimeout(1500);
  await snap('reader-list-end');
  undo = await fail(/\/api\/v1\/entries\?/);
  await go('/starred');
  await page.waitForTimeout(800);
  await snap('reader-list-error');
  await undo();
  await reload('/starred');
  await snap('reader-starred-empty');
  // mark all read, armed
  await go('/unread');
  await settle();
  await page.locator('.listbar__tools .iconbtn').last().click();
  await page.waitForTimeout(500);
  await snap('reader-markall-armed');
  await page.keyboard.press('Escape');
});

test('reader scopes', async () => {
  const feeds = await call('GET', '/feeds');
  const folders = await call('GET', '/folders');
  const id = (k: string) => feeds.find((f: any) => f.url.includes(k)).id;
  await go(`/feed/${id('localfirst')}`);
  await settle();
  await snap('reader-feed');
  await go(`/folder/${folders.find((f: any) => f.name === '技术').id}`);
  await settle();
  await snap('reader-folder');
  await go(`/feed/${id('radio')}`);
  await settle();
  await page.locator('.entry__link').first().click();
  await settle();
  await snap('reader-article-enclosure');
  // worst case: the long-named feed, its longest article open
  await go(`/feed/${id('longname')}`);
  await settle();
  await page.locator('.entry__link').first().click();
  await settle();
  await snap('reader-worst');
  // problem feeds in the sidebar and their own list headers
  const undo = await withProblemFeeds();
  const undoCount = await patch('**/api/v1/counters', (c: any) => ({ ...c, unread: 12_345, feeds: c.feeds.map((f: any) => ({ ...f, unread: f.unread * 137 })), folders: c.folders.map((f: any) => ({ ...f, unread: f.unread * 137 })) }));
  await reload('/unread');
  await snap('reader-worst-counts');
  await go('/feed/9001');
  await page.waitForTimeout(800);
  await snap('reader-feed-error');
  await go('/feed/9002');
  await page.waitForTimeout(800);
  await snap('reader-feed-paused');
  await undo();
  await undoCount();
  // an action that fails reports in a toast
  await reload('/unread');
  // a row's own star button: its failure has no place on screen but the row, which rolls back, so it is a toast
  const undoStar = await fail(/\/api\/v1\/entries\/\d+$/, 0);
  await page.locator('.entry').first().hover();
  await page.locator('.entry__quick .iconbtn').first().click();
  await page.mouse.move(5, 5);
  await page.waitForTimeout(800);
  await snap('reader-toast-offline');
  await undoStar();
});

test('reader dialogs', async () => {
  await reload('/unread');
  await page.keyboard.press('Control+k');
  await expect(page.locator('dialog[open]')).toBeVisible();
  await snap('dialog-palette');
  await page.keyboard.type('zzzz-no-match');
  await page.waitForTimeout(300);
  await snap('dialog-palette-empty');
  await page.keyboard.press('Escape');
  await page.waitForTimeout(300);
  await page.keyboard.press('?');
  await expect(page.locator('dialog[open]')).toBeVisible();
  await snap('dialog-help');
  await page.keyboard.press('Escape');
});

test('reader on a phone', async () => {
  await page.setViewportSize(PHONE);
  await reload('/unread');
  await snap('reader-unread-phone', { phone: true });
  await page.locator('.menu-btn').click();
  await page.waitForTimeout(500);
  await snap('reader-drawer-phone', { phone: true });
  await page.keyboard.press('Escape');
  await page.locator('.entry__link').first().click();
  await settle();
  await snap('reader-article-phone', { phone: true });
  await page.setViewportSize(DESKTOP);
});

// ---------------------------------------------------------------- settings

test('settings sections', async () => {
  const feeds = await call('GET', '/feeds');
  await reload('/settings/feeds');
  await snap('settings-feeds');
  await go(`/settings/feeds?edit=${feeds.find((f: any) => f.url.includes('quiet')).id}`);
  await settle();
  await snap('settings-feeds-editor');
  await reload('/settings/feeds');
  // select two rows: the bulk bar
  const boxes = page.locator('.table__row--feed input[type="checkbox"]');
  if ((await boxes.count()) >= 2) {
    await boxes.nth(0).check();
    await boxes.nth(1).check();
    await page.waitForTimeout(300);
    await snap('settings-feeds-bulk');
  }
  const undo = await withProblemFeeds();
  await reload('/settings/feeds');
  await snap('settings-feeds-worst');
  const tabs = page.locator('.tabs__item');
  if ((await tabs.count()) > 1) {
    await tabs.last().click();
    await page.waitForTimeout(300);
    await snap('settings-feeds-problems');
  }
  for (const [id, name] of [[9001, 'error'], [9002, 'paused'], [9003, 'github']] as const) {
    await reload(`/settings/feeds?edit=${id}`);
    await snap(`settings-feeds-editor-${name}`);
  }
  await reload(`/settings/feeds?edit=${feeds.find((f: any) => f.url.includes('type')).id}`);
  await page.locator('[data-unsub]').click();
  await page.waitForTimeout(500);
  await snap('settings-feeds-editor-unsub-armed');
  await undo();
  await reload('/settings/folders');
  await snap('settings-folders');
  await page.locator('[data-rename]').first().click();
  await page.waitForTimeout(300);
  await snap('settings-folders-renaming');
  await page.keyboard.press('Escape');
  await reload('/settings/folders');
  await page.locator('[data-del]').first().click();
  await page.waitForTimeout(500);
  await snap('settings-folders-delete-armed');
  await reload('/settings/github');
  await snap('settings-github');
  const now = Math.floor(Date.now() / 1000);
  const undoTok = await patch('**/api/v1/github/token', () => ({ configured: true, login: 'someone', state: 'valid', validated_at: now - 3600, rate: { limit: 5000, remaining: 4870, reset_at: now + 1800 }, cooldown_until: null, masked: 'ghp_••••••••••••3f2a' }));
  await reload('/settings/github');
  await snap('settings-github-token');
  await undoTok();
  await reload('/settings/opml');
  await snap('settings-opml');
  await reload('/settings/public');
  await snap('settings-public');
  await reload('/settings/proxies');
  await snap('settings-proxies');
  await page.getByRole('button', { name: '添加代理' }).first().click();
  await page.waitForTimeout(300);
  await snap('settings-proxies-add');
  await page.getByRole('button', { name: '添加代理' }).last().click();
  await page.waitForTimeout(500);
  await snap('settings-proxies-add-errors');
  await reload('/settings/proxies');
  await reload('/settings/general');
  await snap('settings-general');
  const undoWarn = await patch('**/api/v1/system/status', (j: any) => ({ ...j, warnings: ['kek_in_data_dir', 'no_https'] }));
  await reload('/settings/general');
  await snap('settings-general-warnings');
  await undoWarn();
  await reload('/settings/general');
  const num = page.locator('#g-page');
  if (await num.count()) {
    await num.fill('80');
    await page.waitForTimeout(300);
    await snap('settings-general-dirty');
    await reload('/settings/general');
  }
  await reload('/settings/account');
  await snap('settings-account');
  // loading and failing reads of a section
  const release = await hold('**/api/v1/settings');
  await page.goto('/settings/general');
  await snap('settings-loading', { loading: true });
  await release();
  const undoFail = await fail('**/api/v1/proxies');
  await page.goto('/settings/proxies');
  await page.waitForTimeout(1000);
  await snap('settings-error');
  await undoFail();
});

test('settings on a phone', async () => {
  await page.setViewportSize(PHONE);
  await reload('/settings');
  await snap('settings-index-phone', { phone: true });
  await reload('/settings/feeds');
  await snap('settings-feeds-phone', { phone: true });
  await reload('/settings/general');
  await snap('settings-general-phone', { phone: true });
  await page.setViewportSize(DESKTOP);
});

// ---------------------------------------------------------------- the public page (server-rendered)

test('public page', async () => {
  const feeds = await call('GET', '/feeds');
  const folders = await call('GET', '/folders');
  const existing = await call('GET', '/collections');
  const body = {
    title: '每周精选',
    description: '几份关于本地优先、排版和小工具的订阅。',
    enabled: true,
    slug: 'weekly-picks',
    show_content: 'summary',
    publish_feeds: true,
    publish_opml: true,
    folder_ids: [folders.find((f: any) => f.name === '技术').id],
    feed_ids: feeds.filter((f: any) => /type|radio|longname/.test(f.url)).map((f: any) => f.id),
  };
  const list = Array.isArray(existing) ? existing : (existing.items ?? []);
  if (list.length) await call('PATCH', `/collections/${list[0].id}`, body);
  else await call('POST', '/collections', body);
  await reload('/settings/public');
  await snap('settings-public-live');
  await page.locator('#pub-title').fill('每周精选（草稿）');
  await page.waitForTimeout(300);
  await snap('settings-public-dirty');
  await page.goto('/p/weekly-picks');
  await page.waitForTimeout(500);
  await snap('public-page', { whole: true });
  await page.setViewportSize(PHONE);
  await snap('public-page-phone', { whole: true, phone: true });
  await page.setViewportSize(DESKTOP);
  const first = page.locator('main a[href*="/p/weekly-picks/"]').first();
  if (await first.count()) {
    await first.click();
    await page.waitForTimeout(500);
    await snap('public-entry', { whole: true });
  }
});

// ---------------------------------------------------------------- sign out, sign in, failures at start

test('sign in', async () => {
  await reload('/settings/account');
  await page.locator('#logout, button:has-text("退出登录")').first().click();
  await expect(page.locator('#l-user')).toBeVisible();
  await snap('login-ready');
  await page.setViewportSize(PHONE);
  await snap('login-ready-phone', { phone: true });
  await page.setViewportSize(DESKTOP);
  await page.locator('#l-user').fill(USER);
  await page.locator('#l-pass').fill('wrong-password-123');
  await page.getByRole('button', { name: '登录' }).click();
  await page.waitForTimeout(800);
  await snap('login-error');
  const undo = await fail('**/api/v1/auth/login', 429, 'too_many_attempts', 'too many attempts');
  await page.getByRole('button', { name: '登录' }).click();
  await page.waitForTimeout(800);
  await snap('login-ratelimited');
  await undo();
  // the fake rate limit holds the button for its Retry-After: a fresh page forgets it
  await page.reload();
  await page.locator('#l-user').fill(USER);
  await page.locator('#l-pass').fill(PASSWORD);
  await page.getByRole('button', { name: '登录' }).click();
  await expect(page.locator('.reader, .settings').first()).toBeVisible();
  const undoBoot = await fail('**/api/v1/auth/state', 0);
  await page.goto('/unread');
  await page.waitForTimeout(1500);
  await snap('boot-failed');
  await undoBoot();
});

test('nothing threw', () => {
  expect(errors).toEqual([]);
});

// keep the fixtures module referenced for the type checker
void FEEDS;
