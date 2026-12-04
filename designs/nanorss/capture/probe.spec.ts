// Interaction probes for the audit: measures what a screenshot cannot show (layout shift on actions, focus order
// and visibility, touch target sizes, reflow at 320px, tooltips over controls, motion under reduced motion).
// Writes out/probe.json. Same instance and fixtures as the capture.
//   pnpm -C e2e exec playwright test -c ../designs/nanorss/capture/probe.config.ts
import { writeFileSync, mkdirSync } from 'node:fs';
import path from 'node:path';
import { expect, test, type Page } from '@playwright/test';

const OUT = path.join(import.meta.dirname, 'out');
const FEED = (id: string): string => `http://127.0.0.1:8099/f/${id}.xml`;
const USER = 'reader';
const PASSWORD = 'quiet-harbor-lantern-42';
const report: Record<string, unknown> = {};

test.describe.configure({ mode: 'serial' });
let page: Page;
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
const box = (sel: string) => page.locator(sel).first().evaluate((el) => {
  const r = el.getBoundingClientRect();
  return { x: Math.round(r.x * 10) / 10, y: Math.round(r.y * 10) / 10, w: Math.round(r.width * 10) / 10, h: Math.round(r.height * 10) / 10 };
});
/** Boxes of several elements, to compare before and after an action. */
async function boxes(sels: string[]): Promise<Record<string, unknown>> {
  const o: Record<string, unknown> = {};
  for (const s of sels) o[s] = (await page.locator(s).count()) ? await box(s) : null;
  return o;
}
function diff(a: Record<string, any>, b: Record<string, any>): Record<string, unknown> {
  const d: Record<string, unknown> = {};
  for (const k of Object.keys(a)) if (JSON.stringify(a[k]) !== JSON.stringify(b[k])) d[k] = { before: a[k], after: b[k] };
  return d;
}

test.beforeAll(async ({ browser }) => {
  page = await browser.newPage({ viewport: { width: 1360, height: 820 } });
  mkdirSync(OUT, { recursive: true });
});
test.afterAll(async () => {
  writeFileSync(path.join(OUT, 'probe.json'), JSON.stringify(report, null, 2));
});

test('setup and seed', async () => {
  await page.goto('/');
  await page.locator('#s-token').fill(process.env.NANORSS_SETUP_TOKEN ?? '');
  await page.locator('#s-user').fill(USER);
  await page.locator('#s-pass').fill(PASSWORD);
  await page.getByRole('button', { name: '创建账户' }).click();
  await expect(page.locator('.reader')).toBeVisible();
  csrf = (await (await page.request.get('/api/v1/auth/state')).json()).csrf_token;
  const tech = await call('POST', '/folders', { name: '技术' });
  await call('POST', '/folders', { name: '空文件夹' });
  for (const [id, folder] of [['localfirst', tech.id], ['quiet', tech.id], ['type', null], ['radio', null], ['longname', null]] as const)
    await call('POST', '/feeds', { url: FEED(id), folder_id: folder });
  await page.waitForTimeout(1500);
  await page.goto('/unread');
  await page.waitForTimeout(800);
});

test('layout shift on actions (desktop)', async () => {
  const shift: Record<string, unknown> = {};
  const list = ['.listbar', '.listbar__title h1', '.listbar__tools', '.seg', '.entries .entry:nth-of-type(2)', '.artbar', '.article__title'];
  // open an article
  let a = await boxes(list);
  await page.locator('.entry__link').nth(1).click();
  await page.waitForTimeout(600);
  let b = await boxes(list);
  shift['open article'] = diff(a, b);
  // star and unstar from the article bar
  const bar = ['.artbar', '.artbar__acts', '.artbar [data-tip-key="s"]', '.artbar [data-tip-key="m"]', '.article__title'];
  a = await boxes(bar);
  await page.keyboard.press('s');
  await page.waitForTimeout(400);
  b = await boxes(bar);
  shift['star (s)'] = diff(a, b);
  await page.keyboard.press('m');
  await page.waitForTimeout(400);
  shift['mark unread (m)'] = diff(b, await boxes(bar));
  // unread / all switch
  a = await boxes(['.listbar', '.listbar__title', '.seg', '.listbar__tools']);
  await page.locator('.seg__item').nth(1).click();
  await page.waitForTimeout(700);
  shift['switch to all'] = diff(a, await boxes(['.listbar', '.listbar__title', '.seg', '.listbar__tools']));
  // arm mark-all
  await page.goto('/unread');
  await page.waitForTimeout(700);
  a = await boxes(['.listbar__title h1', '.listbar__count', '.seg', '.listbar__tools', '.listbar__tools > :last-child']);
  await page.keyboard.press('Shift+A');
  await page.waitForTimeout(500);
  b = await boxes(['.listbar__title h1', '.listbar__count', '.seg', '.listbar__tools', '.listbar__tools > :last-child']);
  shift['arm mark-all (Shift+A)'] = diff(a, b);
  await page.keyboard.press('Escape');
  // refresh: the spinner must not move neighbours
  a = await boxes(['.listbar__tools', '.seg', '.listbar__count']);
  await page.keyboard.press('r');
  await page.waitForTimeout(120);
  shift['refresh (r) busy'] = diff(a, await boxes(['.listbar__tools', '.seg', '.listbar__count']));
  // the row heights in the list: all the same?
  report.rowHeights = await page.locator('.entry__link').evaluateAll((els) => [...new Set(els.map((e) => Math.round(e.getBoundingClientRect().height * 10) / 10))]);
  // clamp leak: summaries whose content is taller than their box and that have a visible partial line
  report.summaryLeak = await page.locator('.entry__summary').evaluateAll((els) =>
    els.slice(0, 30).map((e) => {
      const cs = getComputedStyle(e);
      const lh = parseFloat(cs.lineHeight);
      const h = e.getBoundingClientRect().height;
      return { h: Math.round(h * 10) / 10, lines: Math.round((h / lh) * 100) / 100, overflow: e.scrollHeight > e.clientHeight + 1 };
    }).filter((x) => x.overflow && Math.abs(x.lines - Math.round(x.lines)) > 0.05),
  );
  report.shift = shift;
});

test('focus order and visibility (desktop reader)', async () => {
  await page.goto('/unread');
  await page.waitForTimeout(700);
  await page.locator('body').click({ position: { x: 1300, y: 800 } });
  const seen: unknown[] = [];
  for (let i = 0; i < 28; i++) {
    await page.keyboard.press('Tab');
    seen.push(
      await page.evaluate(() => {
        const el = document.activeElement as HTMLElement | null;
        if (!el || el === document.body) return null;
        const cs = getComputedStyle(el);
        const r = el.getBoundingClientRect();
        const ring = (cs.outlineStyle !== 'none' && parseFloat(cs.outlineWidth) > 0) || cs.boxShadow !== 'none';
        const name = el.getAttribute('aria-label') ?? el.textContent?.trim().slice(0, 30) ?? '';
        return { tag: el.tagName.toLowerCase(), cls: el.className.toString().slice(0, 40), name, ring, onscreen: r.bottom > 0 && r.top < innerHeight && r.width > 0 };
      }),
    );
  }
  report.tabOrderReader = seen;
});

test('touch targets and reflow (phone, coarse pointer)', async ({ browser }) => {
  const ctx = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, deviceScaleFactor: 3, storageState: await page.context().storageState() });
  const p = await ctx.newPage();
  const small: Record<string, unknown[]> = {};
  const overflow: Record<string, unknown> = {};
  for (const route of ['/unread', '/settings', '/settings/feeds', '/settings/general', '/settings/public', '/settings/proxies', '/settings/folders', '/settings/account']) {
    await p.goto(route);
    await p.waitForTimeout(900);
    small[route] = await p.evaluate(() =>
      [...document.querySelectorAll<HTMLElement>('a[href], button, input, [role="button"], [role="switch"], select, summary, label.check')]
        .filter((el) => {
          const r = el.getBoundingClientRect();
          const cs = getComputedStyle(el);
          return r.width > 0 && r.height > 0 && cs.visibility !== 'hidden' && !el.closest('[hidden], dialog:not([open]), [inert]') && r.bottom > 0 && r.top < innerHeight * 3;
        })
        .map((el) => {
          const r = el.getBoundingClientRect();
          return { el: `${el.tagName.toLowerCase()}.${el.className.toString().split(' ')[0]}`, name: (el.getAttribute('aria-label') ?? el.textContent ?? '').trim().slice(0, 24), w: Math.round(r.width), h: Math.round(r.height) };
        })
        .filter((x) => x.w < 44 || x.h < 44),
    );
    overflow[route] = await p.evaluate(() => ({ scrollW: document.documentElement.scrollWidth, clientW: document.documentElement.clientWidth }));
  }
  report.smallTargetsPhone = small;
  // reflow at 320 CSS px (WCAG 1.4.10)
  await p.setViewportSize({ width: 320, height: 640 });
  for (const route of ['/unread', '/settings/feeds', '/settings/general', '/settings/public']) {
    await p.goto(route);
    await p.waitForTimeout(800);
    overflow[`320 ${route}`] = await p.evaluate(() => {
      const wide = [...document.querySelectorAll<HTMLElement>('body *')].filter((el) => el.getBoundingClientRect().right > document.documentElement.clientWidth + 1 && getComputedStyle(el).position !== 'fixed').slice(0, 6).map((el) => `${el.tagName.toLowerCase()}.${el.className.toString().split(' ')[0]} right=${Math.round(el.getBoundingClientRect().right)}`);
      return { scrollW: document.documentElement.scrollWidth, clientW: document.documentElement.clientWidth, wide };
    });
  }
  // the article on a phone: anything wider than the screen?
  await p.setViewportSize({ width: 390, height: 844 });
  const feeds = await (await p.request.get('/api/v1/feeds')).json();
  const longId = feeds.find((f: any) => f.url.includes('longname')).id;
  await p.goto(`/feed/${longId}`);
  await p.waitForTimeout(800);
  await p.locator('.entry__link').first().click();
  await p.waitForTimeout(800);
  overflow['phone article (long feed name)'] = await p.evaluate(() =>
    [...document.querySelectorAll<HTMLElement>('.pane--article *')].filter((el) => el.getBoundingClientRect().right > innerWidth + 1).slice(0, 8).map((el) => `${el.tagName.toLowerCase()}.${el.className.toString().split(' ')[0]} right=${Math.round(el.getBoundingClientRect().right)}`),
  );
  report.overflow = overflow;
  await ctx.close();
});

test('tooltips over neighbours', async () => {
  const feeds = await call('GET', '/feeds');
  await page.goto(`/feed/${feeds[0].id}`);
  await page.waitForTimeout(800);
  const res: Record<string, unknown> = {};
  for (const sel of ['.listbar a.iconbtn', '.listbar__tools .iconbtn', '.sidebar .iconbtn, .pane--nav .iconbtn']) {
    if (!(await page.locator(sel).count())) continue;
    await page.locator(sel).first().hover();
    await page.waitForTimeout(700);
    res[sel] = await page.evaluate(() => {
      const tip = document.querySelector<HTMLElement>('.tip, [role="tooltip"]');
      if (!tip) return 'no tooltip element';
      const t = tip.getBoundingClientRect();
      const hits = [...document.querySelectorAll<HTMLElement>('button, a[href], input')]
        .filter((el) => {
          const r = el.getBoundingClientRect();
          return r.width > 0 && r.left < t.right && r.right > t.left && r.top < t.bottom && r.bottom > t.top;
        })
        .map((el) => el.getAttribute('aria-label') ?? el.textContent?.trim().slice(0, 20));
      return { tip: tip.textContent?.trim(), covers: hits };
    });
    await page.mouse.move(5, 5);
    await page.waitForTimeout(300);
  }
  report.tooltips = res;
});

test('reduced motion', async () => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 800, height: 800 });
  await page.goto('/unread');
  await page.waitForTimeout(700);
  await page.locator('.menu-btn').click();
  await page.waitForTimeout(30);
  report.reducedMotionDrawer = await page.evaluate(() => document.getAnimations().map((a) => ({ name: (a as CSSAnimation).animationName ?? (a as CSSTransition).transitionProperty, dur: (a.effect?.getTiming().duration ?? 0).toString() })));
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.setViewportSize({ width: 1360, height: 820 });
});
