// The flows that are checked by hand before a release, in three browser engines. The tests share one page and
// one instance and run in order: each builds on what the one before left (an account, a feed, folders).
import { expect, test, type Page } from '@playwright/test';

const FEEDS = 'http://127.0.0.1:8099';
const USER = 'e2e';
const PASSWORD = 'correct-horse-battery-9';

test.describe.configure({ mode: 'serial' });

let page: Page;
const errors: string[] = [];
test.beforeAll(async ({ browser }) => {
  page = await browser.newPage();
  page.on('pageerror', (e) => errors.push(e.message));
});
test.afterAll(async () => {
  await page.close();
});

test('setup creates the first account and opens an empty reader', async () => {
  await page.goto('/');
  await page.locator('#s-token').fill(process.env.NANORSS_SETUP_TOKEN ?? '');
  await page.locator('#s-user').fill(USER);
  await page.locator('#s-pass').fill(PASSWORD);
  await page.getByRole('button', { name: '创建账户' }).click();
  await expect(page.locator('.reader')).toBeVisible();
  await expect(page.getByText('还没有订阅')).toBeVisible();
});

test('a feed is added by its address and its articles are listed', async () => {
  await page.locator('.empty .btn--primary').click();
  await page.locator('#add-url').fill(`${FEEDS}/a/feed.xml`);
  await page.locator('#add-url').press('Enter');
  // one address found: the dialog shows it, with nothing to choose
  await expect(page.locator('dialog[open] .choice--only')).toHaveCount(1);
  await page.locator('dialog[open] .dialog__foot .btn--primary').click();
  await expect(page.locator('dialog[open]')).toHaveCount(0);
  await page.goto('/all');
  await expect(page.locator('.entry')).toHaveCount(12);
});

test('an article opens with its text; the bars stay outside what scrolls', async () => {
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

test('the keyboard reads: j opens the next article, s stars it, m marks it unread', async () => {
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

test('one press on Save reports a missing address on its field', async () => {
  // the error used to appear on mouse-down and move the button from under the pointer: the click was lost
  await page.goto('/settings/feeds');
  await page.locator('[data-edit]').first().click();
  await page.locator('#ef-url').fill('');
  await page.locator('form.table__edit .formactions .btn--primary').click();
  await expect(page.locator('#ef-url-error')).toBeVisible();
  await expect(page.locator('#ef-url')).toBeFocused();
  await page.locator('form.table__edit .formactions').getByRole('button', { name: '取消' }).click();
  await expect(page.locator('form.table__edit')).toHaveCount(0);
});

test('folders are reordered with one request, and an empty name does not cancel a rename', async () => {
  await page.goto('/settings/folders');
  for (const name of ['Alpha', 'Beta']) {
    await page.locator('#new-folder').fill(name);
    await page.locator('#new-folder').press('Enter');
    await expect(page.locator('ul.table .table__name', { hasText: name })).toBeVisible();
  }
  const changes: string[] = [];
  page.on('request', (r) => {
    if (r.method() !== 'GET') changes.push(`${r.method()} ${new URL(r.url()).pathname}`);
  });
  await page.getByRole('button', { name: '下移 Alpha' }).click();
  await expect(page.locator('ul.table .table__name')).toHaveText(['Beta', 'Alpha']);
  await expect.poll(() => changes).toEqual(['PUT /api/v1/folders/order']);
  await page.reload();
  await expect(page.locator('ul.table .table__name')).toHaveText(['Beta', 'Alpha']);

  const row = page.locator('ul.table > li').nth(1);
  const height = (await row.boundingBox())?.height;
  await page.getByRole('button', { name: '重命名 Alpha' }).click();
  const field = page.locator('ul.table input.input');
  await expect(field).toBeFocused();
  // the editor is as tall as the row's own actions: opening it does not change the row
  expect((await row.boundingBox())?.height).toBe(height);
  await field.fill('');
  await page.locator('ul.table form .btn--primary').click();
  await expect(field).toHaveAttribute('aria-invalid', 'true');
  await expect(field).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(field).toHaveCount(0);
  await expect(page.locator('ul.table .table__name')).toHaveText(['Beta', 'Alpha']);
});

test('an unsaved setting floats the save bar; Discard puts back exactly what was loaded', async () => {
  await page.goto('/settings/general');
  const bar = page.locator('.savebar');
  const interval = await page.locator('#g-interval').inputValue();
  await expect(bar).not.toHaveClass(/is-dirty/);
  await page.locator('#g-page').fill('20');
  await expect(bar).toHaveClass(/is-dirty/);
  await bar.getByRole('button', { name: '放弃修改' }).click();
  await expect(bar).not.toHaveClass(/is-dirty/);
  // "Discard" used to divide the interval by 60 a second time
  await expect(page.locator('#g-interval')).toHaveValue(interval);
  await expect(page.locator('#g-page')).toHaveValue('50');
});

/** Would the browser ask before this page is closed or reloaded? */
const asksBeforeLeaving = (): Promise<boolean> =>
  page.evaluate(() => {
    const ev = new Event('beforeunload', { cancelable: true });
    window.dispatchEvent(ev);
    return ev.defaultPrevented;
  });

test('unsaved settings wait while another section is used, and the navigation says which section has them', async () => {
  await page.goto('/settings/general');
  const general = page.locator('a.navitem[href="/settings/general"]');
  const mark = general.locator('.navitem__mark');
  await expect(mark).toHaveCount(0);
  expect(await asksBeforeLeaving()).toBe(false);
  await page.locator('#g-page').fill('20');
  await expect(mark).toHaveText('未保存');
  expect(await asksBeforeLeaving()).toBe(true);

  await page.locator('a.navitem[href="/settings/folders"]').click();
  await expect(page.locator('#new-folder')).toBeVisible();
  await expect(mark).toHaveText('未保存');
  await general.click();
  await expect(page.locator('#g-page')).toHaveValue('20');
  await expect(page.locator('.savebar')).toHaveClass(/is-dirty/);

  await page.locator('.savebar').getByRole('button', { name: '放弃修改' }).click();
  await expect(page.locator('#g-page')).toHaveValue('50');
  await expect(mark).toHaveCount(0);
  expect(await asksBeforeLeaving()).toBe(false);
});

test('the password of a proxy is removed only when that is asked for; an empty box keeps it', async () => {
  await page.goto('/settings/proxies');
  await page.locator('.pagehead__actions .btn--primary').click();
  await page.locator('#px-name').fill('Local');
  await page.locator('#px-host').fill('127.0.0.1');
  await page.locator('#px-user').fill('reader');
  await page.locator('#px-pass').fill('made-up-secret');
  const save = page.locator('form.group .group__actions .btn--primary');
  await save.click();
  const row = page.locator('ul.table .table__row');
  await expect(row).toContainText('已设置密码');

  const edit = page.getByRole('button', { name: '编辑 Local' });
  await edit.click();
  await expect(page.getByRole('button', { name: '清除密码' })).toBeVisible();
  await save.click();
  await expect(page.locator('form.group')).toHaveCount(0);
  await expect(row).toContainText('已设置密码');

  await edit.click();
  const clear = page.getByRole('button', { name: '清除密码' });
  const width = (await clear.boundingBox())?.width;
  await clear.click();
  // the same button, as wide as before, now takes the request back; nothing was sent yet
  const undo = page.getByRole('button', { name: '撤销' });
  await expect(undo).toBeFocused();
  expect((await undo.boundingBox())?.width).toBe(width);
  await expect(page.locator('#px-pass')).toBeDisabled();
  await expect(page.locator('#px-pass-hint')).toHaveText('保存后清除原密码');
  await save.click();
  await expect(page.locator('form.group')).toHaveCount(0);
  await expect(row).not.toContainText('已设置密码');

  // nothing to remove: the button is not offered
  await edit.click();
  await expect(page.locator('#px-pass')).toBeEnabled();
  await expect(page.locator('form.group .swap')).toHaveCount(0);
  await page.locator('form.group .group__actions').getByRole('button', { name: '取消' }).click();
  await expect(page.locator('form.group')).toHaveCount(0);
});

test('at phone width an article scrolls between two bars and the page itself does not', async () => {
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
  await page.setViewportSize({ width: 1360, height: 820 });
});

test('signing out shows the sign-in page; signing in returns to the page one was on, without the unsaved settings', async () => {
  await page.goto('/settings/general');
  await page.locator('#g-page').fill('20');
  await expect(page.locator('.navitem__mark')).toHaveCount(1);
  await page.locator('a.navitem[href="/settings/account"]').click();
  await page.getByRole('button', { name: '退出登录' }).click();
  await expect(page.locator('#l-user')).toBeVisible();
  await page.locator('#l-user').fill(USER);
  await page.locator('#l-pass').fill(PASSWORD);
  await page.getByRole('button', { name: '登录' }).click();
  await expect(page.locator('#a-cur')).toBeVisible();
  // what was typed and not saved does not wait for whoever signs in next
  await expect(page.locator('.navitem__mark')).toHaveCount(0);
  await page.locator('a.navitem[href="/settings/general"]').click();
  await expect(page.locator('#g-page')).toHaveValue('50');
  await page.goto('/unread');
  await expect(page.locator('.reader')).toBeVisible();
});

test('nothing threw along the way', () => {
  expect(errors).toEqual([]);
});
