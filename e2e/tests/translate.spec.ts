// Long articles are translated in parts, ahead of the reading, by a made-up OpenAI-compatible service (lib/origin.ts).
import type { Page } from '@playwright/test';
import { type App, expect, test } from '../fixtures.ts';
import type { Reply } from '../lib/origin.ts';

const SCROLLER = '.pane--article .pane__scroll';

/** The long article, open, with the service set up; `reply` says what it does with each request. */
async function openLong(page: Page, app: App, reply: (n: number) => Reply = () => ({})): Promise<void> {
  Object.assign(app.origin.translator, { calls: 0, reply });
  await app.subscribe('long');
  await app.api.patch('/settings', {
    translate_provider: 'openai',
    translate_openai_base: `${app.origin.url}/v1`,
    translate_openai_model: 'made-up',
  });
  await page.goto('/all');
  await page.locator('.entry__link').first().click();
  await expect(page.locator('.article__title')).toHaveText('Long Reads 1');
}

const done = (page: Page) => page.locator('.part[lang="zh-Hans"]');
const scrollTo = (page: Page, at: number) =>
  page.locator(SCROLLER).evaluate((s, at) => void (s.scrollTop = s.scrollHeight * at), at);

/** The first paragraph that starts inside the window, and how far from the window's top. */
const reading = (page: Page) =>
  page.locator(SCROLLER).evaluate((s) => {
    const edge = s.getBoundingClientRect().top;
    const p = Array.from(s.querySelectorAll('.prose p')).find((el) => el.getBoundingClientRect().top >= edge)!;
    return { number: /¶\d+/.exec(p.textContent ?? '')?.[0], top: Math.round(p.getBoundingClientRect().top - edge) };
  });

test('a long article is translated a part at a time, the next one before the reader gets there', async ({ page, app }) => {
  await openLong(page, app);
  await page.keyboard.press('t');
  await expect(page.locator('.article__title')).toContainText('译 Long Reads 1');
  // the part on screen and the one after it; then nothing while the reader stays
  await expect(done(page)).toHaveCount(2);
  const total = await page.locator('.part').count();
  expect(total).toBeGreaterThan(5);
  await expect(page.locator('.pane--article')).toContainText(`已译 2 / ${total}`);
  await expect(page.locator('.gap')).toHaveCount(1);
  await expect(page.locator('.gap')).toContainText('以下为原文，读到这里之前会译好');
  await page.waitForTimeout(600);
  expect(app.origin.translator.calls).toBe(2);
  // near the end of what is translated: the third comes, and what is being read does not move
  await page.locator('.gap').evaluate((gap, sel) => {
    const s = document.querySelector(sel)!;
    s.scrollTop += gap.getBoundingClientRect().top - s.getBoundingClientRect().bottom - 100;
  }, SCROLLER);
  const before = await reading(page);
  await expect(done(page)).toHaveCount(3);
  expect(await reading(page)).toEqual(before);
  // the original again: nothing more is asked for, wherever the reader goes
  await page.keyboard.press('t');
  await expect(page.locator('.part')).toHaveCount(0);
  await scrollTo(page, 0.9);
  await page.waitForTimeout(600);
  expect(app.origin.translator.calls).toBe(3);
});

test('a translation starts where the reader is; the rest fills in around it without moving the text', async ({ page, app }) => {
  await openLong(page, app, () => ({ delay: 30 }));
  await scrollTo(page, 0.5);
  const original = await reading(page);
  await page.keyboard.press('t');
  await expect(done(page).nth(1)).toBeVisible();
  await page.waitForTimeout(600);
  // that part and what is near below it, nothing above
  expect(await done(page).count()).toBeLessThanOrEqual(3);
  const started = await reading(page);
  // the paragraph across the top edge stays; the next one may be pushed down by the longer translation
  expect(started.number).toBe(original.number);
  expect(started.top - original.top).toBeLessThan(200);
  await expect(page.locator('.part').first()).not.toHaveAttribute('lang', /./);
  const before = await reading(page);
  // clicked where it is, not scrolled to
  await page.getByRole('button', { name: /翻译剩余部分/ }).first().dispatchEvent('click');
  await expect(page.locator('.gap')).toHaveCount(0);
  await expect(page.locator('.pane--article')).not.toContainText('已译');
  const after = await reading(page);
  expect(after.number).toBe(before.number);
  expect(Math.abs(after.top - before.top)).toBeLessThanOrEqual(2);
  // kept whole: opened again without a request
  const { calls } = app.origin.translator;
  await page.reload();
  await expect(page.locator('.article__title')).toContainText('译 Long Reads 1');
  await expect(page.locator('.part[lang="zh-Hans"]')).toHaveCount(1);
  expect(app.origin.translator.calls).toBe(calls);
});

test('a rate limit counts down and goes on; a failure waits for the reader', async ({ page, app }) => {
  await openLong(page, app, (n) => (n === 2 ? { status: 429, retryAfter: 3 } : n === 4 ? { status: 500 } : {}));
  await page.keyboard.press('t');
  await expect(page.locator('.gap')).toContainText(/\d 秒后重试/);
  await expect(done(page)).toHaveCount(2);
  await page.locator('.gap').scrollIntoViewIfNeeded();
  await expect(page.locator('.gap--failed')).toContainText('这一部分没有译好');
  await page.waitForTimeout(600);
  expect(app.origin.translator.calls).toBe(4);
  await page.locator('.gap--failed').getByRole('button', { name: '重试' }).click();
  await expect(done(page)).toHaveCount(3);
  await expect(page.locator('.gap--failed')).toHaveCount(0);
});
