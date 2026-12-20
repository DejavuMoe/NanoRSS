// Reading: subscribing, opening articles, the keyboard, and the layout at desktop and phone width.
import { expect, test } from '../fixtures.ts';

test('a feed is added by its address and its articles are listed', async ({ page, app }) => {
  await page.goto('/');
  await page.locator('.empty .btn--primary').click();
  await page.locator('#add-url').fill(app.origin.fixed('a'));
  await page.locator('#add-url').press('Enter');
  // one address found: the dialog shows it, with nothing to choose
  await expect(page.locator('dialog[open] .choice--only')).toHaveCount(1);
  await page.locator('dialog[open] .dialog__foot .btn--primary').click();
  await expect(page.locator('dialog[open]')).toHaveCount(0);
  await page.goto('/all');
  await expect(page.locator('.entry')).toHaveCount(12);
});

test('an article opens with its text; the bars stay outside what scrolls', async ({ page, app }) => {
  await app.subscribe('a');
  await page.goto('/all');
  await page.locator('.entry__link').first().click();
  await expect(page.locator('.article__title')).toHaveText('Local First Weekly 1');
  await expect(page.locator('.pane--article .prose')).toContainText('first paragraph');
  const where = await page.evaluate(() => {
    const list = document.querySelector('.pane--list .pane__scroll')!;
    const article = document.querySelector('.pane--article .pane__scroll')!;
    article.scrollTop = 400;
    return {
      listBarScrolls: list.contains(document.querySelector('.listbar')),
      articleBarScrolls: article.contains(document.querySelector('.artbar')),
      articleScrolled: article.scrollTop > 0,
      barTop: Math.round(document.querySelector('.artbar')!.getBoundingClientRect().top),
      pageScrolls: document.documentElement.scrollHeight > window.innerHeight + 1,
    };
  });
  expect(where).toEqual({ listBarScrolls: false, articleBarScrolls: false, articleScrolled: true, barTop: 0, pageScrolls: false });
});

test('the keyboard reads: j opens the next article, s stars it, m marks it unread', async ({ page, app }) => {
  await app.subscribe('a');
  await page.goto('/all');
  await page.locator('.entry__link').first().click();
  await expect(page.locator('.article__title')).toHaveText('Local First Weekly 1');
  await page.locator('.entry__link').first().focus();
  await page.keyboard.press('j');
  await expect(page.locator('.article__title')).toHaveText('Local First Weekly 2');
  const star = page.locator('.artbar__acts [data-tip-key="s"]');
  await expect(star).toHaveAttribute('aria-pressed', 'false');
  await page.keyboard.press('s');
  await expect(star).toHaveAttribute('aria-pressed', 'true');
  const row = page.locator('.entry.is-selected');
  await expect(row).toHaveClass(/is-read/);
  await page.keyboard.press('m');
  await expect(row).not.toHaveClass(/is-read/);
});

test('a hidden list cannot arm mark-all or capture Escape in focus mode', async ({ page, app }) => {
  await app.subscribe('a');
  await page.goto('/all');
  await page.locator('.entry__link').first().click();
  await expect(page.locator('.article__title')).toBeVisible();
  const mark = page.locator('[data-tip-key="Shift+A"]');
  await expect(mark).toBeEnabled();
  await page.keyboard.press('f');
  await expect(page.locator('.pane--list')).toBeHidden();
  await page.keyboard.press('Shift+A');
  await expect(mark).toHaveAttribute('aria-expanded', 'false');
  await page.keyboard.press('Escape');
  await expect(mark).toBeVisible();
  await page.keyboard.press('Shift+A');
  await expect(mark).toHaveAttribute('aria-expanded', 'true');
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(mark).toHaveAttribute('aria-expanded', 'false');
});

test('n moves the only highlight and the star and read shortcuts without opening the row', async ({ page, app }) => {
  await app.subscribe('a');
  await page.goto('/all');
  const links = page.locator('.entry__link');
  await links.first().click();
  await expect(page.locator('.article__title')).toHaveText('Local First Weekly 1');
  await page.keyboard.press('n');
  const row = page.locator('.entry.is-selected');
  await expect(row).toHaveCount(1);
  await expect(row).toContainText('Local First Weekly 2');
  await expect(links.first()).toHaveAttribute('aria-current', 'true');
  await page.keyboard.press('s');
  await expect(row.locator('[aria-pressed]')).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('m');
  await expect(row).toHaveClass(/is-read/);
  await expect(page.locator('.artbar__acts [data-tip-key="s"]')).toHaveAttribute('aria-pressed', 'false');
  await page.keyboard.press('f');
  await expect(page.locator('.pane--list')).toBeHidden();
  await page.keyboard.press('s');
  await expect(page.locator('.artbar__acts [data-tip-key="s"]')).toHaveAttribute('aria-pressed', 'true');
  await expect(row.locator('[aria-pressed]')).toHaveAttribute('aria-pressed', 'true');
});

test('a feed list failure on a settings landing is visible and retryable in the reader', async ({ page, app }) => {
  await app.subscribe('a');
  await page.route('**/api/v1/feeds', (route) => route.abort(), { times: 1 });
  await page.goto('/settings/general');
  await page.getByRole('link', { name: '返回阅读' }).click();
  const list = page.locator('.pane--list');
  await expect(list.getByRole('alert')).toContainText('无法读取订阅列表');
  await expect(page.locator('#toasts')).toContainText('无法读取订阅列表');
  await list.getByRole('button', { name: '重试' }).click();
  await expect(list.locator('.entry')).toHaveCount(12);
});

test('native close restores focus and a pending subscription locks the candidate controls', async ({ page, app }) => {
  await page.goto('/');
  const add = page.locator('.empty .btn--primary');
  await add.press('Enter');
  const dialog = page.locator('dialog[open]');
  await dialog.evaluate((el: HTMLDialogElement) => el.close());
  await expect(add).toBeFocused();
  await add.press('Enter');
  const url = app.origin.fixed('a');
  await page.route('**/feeds/discover', (route) =>
    route.fulfill({ json: { candidates: [{ url }, { url: url + '?second' }] } }),
  );
  await page.locator('#add-url').fill(url);
  await page.locator('#add-url').press('Enter');
  const candidates = dialog.getByRole('radio');
  await expect(candidates).toHaveCount(2);
  const gate = Promise.withResolvers<void>();
  await page.route('**/api/v1/feeds', async (route) => {
    await gate.promise;
    await route.continue();
  });
  await dialog.getByRole('button', { name: '订阅', exact: true }).click();
  try {
    await expect(dialog.getByRole('button', { name: '返回' })).toBeDisabled();
    await expect(candidates.last()).toBeDisabled();
  } finally {
    gate.resolve();
  }
  await expect(dialog).toHaveCount(0);
});

test('at phone width an article scrolls between two bars and the page itself does not', async ({ page, app }) => {
  await app.subscribe('a');
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/all');
  await page.locator('.entry__link').first().click();
  await expect(page.locator('.article__title')).toBeVisible();
  const where = await page.evaluate(() => {
    const scroller = document.querySelector('.pane--article .pane__scroll')!;
    scroller.scrollTop = 300;
    return {
      list: getComputedStyle(document.querySelector('.pane--list')!).display,
      scrolled: scroller.scrollTop > 0,
      barTop: Math.round(document.querySelector('.artbar')!.getBoundingClientRect().top),
      actionsFromBottom: Math.round(window.innerHeight - document.querySelector('.mobile-actions')!.getBoundingClientRect().bottom),
      pageWider: document.documentElement.scrollWidth > window.innerWidth,
      pageScrolls: document.documentElement.scrollHeight > window.innerHeight + 1,
    };
  });
  expect(where).toEqual({ list: 'none', scrolled: true, barTop: 0, actionsFromBottom: 0, pageWider: false, pageScrolls: false });
});

test('translation: the button shows once a service is set, a missing key is said in place, and t presses it', async ({ page, app }) => {
  await app.subscribe('a');
  await page.goto('/all');
  await page.locator('.entry__link').first().click();
  await expect(page.locator('.article__title')).toBeVisible();
  // not set up: no button, and the key does nothing
  const button = page.locator('.artbar__acts [data-tip-key="t"]');
  await expect(button).toHaveCount(0);
  await app.api.patch('/settings', { translate_provider: 'azure' });
  await page.goto('/all');
  await page.locator('.entry__link').first().click();
  await expect(button).toBeVisible();
  await page.keyboard.press('t');
  // no key saved: nothing is sent anywhere, the reason sits above the text, and the button is not pressed
  await expect(page.locator('.pane--article .failure')).toContainText('还没有保存翻译服务的密钥');
  await expect(button).toHaveAttribute('aria-pressed', 'false');
  await expect(page.locator('.pane--article .prose')).toContainText('first paragraph');
});
