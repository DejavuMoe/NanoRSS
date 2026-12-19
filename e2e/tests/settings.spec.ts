// Settings: forms that answer the first press, folder order, the save bar, unsaved settings, proxy passwords,
// signing out and in.
import { expect, test, PASSWORD, USER } from '../fixtures.ts';
import type { Page } from '@playwright/test';

test('a missing English catalog leaves Chinese selected at boot and on change, then retries', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('nanorss.lang', 'en'));
  await page.route('**/i18n/en.json', (route) => route.abort());
  await page.goto('/settings/general');
  const lang = page.locator('#g-lang');
  await expect(lang).toHaveText('简体中文');
  await lang.click();
  await page.getByRole('option', { name: 'English' }).click();
  await expect(page.getByText('无法加载英文界面，请稍后再试', { exact: true }).first()).toBeVisible();
  await expect(lang).toHaveText('简体中文');
  await page.unroute('**/i18n/en.json');
  await lang.click();
  await page.getByRole('option', { name: 'English' }).click();
  await expect(lang).toHaveText('English');
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  await expect(page.getByText('Language', { exact: true })).toBeVisible();
});

test('zero stays visible until adaptive scheduling clears the fixed interval error', async ({ page, app }) => {
  await app.subscribe('a');
  await page.goto('/settings/feeds');
  await page.locator('[data-edit]').first().click();
  const mode = page.locator('#ef-interval-mode');
  const minutes = page.locator('#ef-interval');
  await mode.click();
  await page.getByRole('option', { name: '固定间隔' }).click();
  await minutes.fill('0');
  await minutes.blur();
  await expect(minutes).toHaveValue('0');
  await expect(page.locator('#ef-interval-error')).toContainText('5–1440');
  await mode.click();
  await page.getByRole('option', { name: '自适应' }).click();
  await expect(minutes).toBeDisabled();
  await expect(page.locator('#ef-interval-error')).toHaveCount(0);
  await expect(minutes).not.toHaveAttribute('aria-invalid', 'true');
});

test('a missing proxy list blocks feed editing until retry and folding closes the editor', async ({ page, app }) => {
  await app.subscribe('a');
  await page.route('**/api/v1/proxies', (route) => route.abort(), { times: 1 });
  await page.goto('/settings/feeds');
  await expect(page.getByRole('alert')).toContainText('无法读取这个分区需要的数据');
  await expect(page.locator('[data-edit]')).toHaveCount(0);
  await page.getByRole('button', { name: '重试' }).click();
  await page.locator('[data-edit]').click();
  await expect(page.locator('#ef-url')).toBeVisible();
  const fold = page.getByRole('button', { name: /未分类/ });
  await fold.click();
  await expect(page.locator('#ef-url')).toHaveCount(0);
  await fold.click();
  await expect(page.locator('[data-edit]')).toBeVisible();
  await expect(page.locator('#ef-url')).toHaveCount(0);
});

test('a busy refresh displays the feed as it was when the queue drained', async ({ page, app }) => {
  const { id } = await app.subscribe('a');
  await page.goto('/settings/feeds');
  let drained = false;
  await page.route(`**/feeds/${id}/refresh`, (route) => route.fulfill({ status: 409, json: { error: { code: 'busy' } } }));
  await page.route('**/system/status', (route) => {
    drained = true;
    return route.fulfill({ json: { fetching: 0, queued: 0 } });
  });
  await page.route(`**/feeds/${id}`, async (route) => {
    const response = await route.fetch();
    const feed = await response.json();
    await route.fulfill({ json: drained ? { ...feed, title: 'Updated title' } : feed });
  });
  await page.getByRole('button', { name: /^刷新 / }).click();
  await expect(page.getByRole('link', { name: 'Updated title' })).toBeVisible();
});

test('refresh all sends only one request while the first answer is pending', async ({ page, app }) => {
  await app.subscribe('a');
  await page.goto('/settings/feeds');
  const gate = Promise.withResolvers<void>();
  let requests = 0;
  await page.route('**/api/v1/feeds/refresh', async (route) => {
    requests++;
    await gate.promise;
    await route.continue();
  });
  const refresh = page.getByRole('button', { name: '全部刷新' });
  try {
    await refresh.evaluate((el: HTMLButtonElement) => {
      el.click();
      el.click();
    });
    await expect(refresh).toHaveAttribute('aria-busy', 'true');
  } finally {
    gate.resolve();
  }
  await expect(refresh).toBeEnabled();
  expect(requests).toBe(1);
});

test('one press on Save reports a missing address on its field', async ({ page, app }) => {
  await app.subscribe('a');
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

test('folders are reordered with one request, and an empty name does not cancel a rename', async ({ page }) => {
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
  const rowBox = await row.boundingBox();
  expect(rowBox).not.toBeNull();
  const height = rowBox?.height ?? 0;
  expect(height).toBeGreaterThan(0);
  await page.getByRole('button', { name: '重命名 Alpha' }).click();
  const field = page.locator('ul.table input.input');
  await expect(field).toBeFocused();
  // the editor is as tall as the row's own actions: opening it does not change the row
  const openBox = await row.boundingBox();
  expect(openBox).not.toBeNull();
  expect(openBox?.height ?? 0).toBeCloseTo(height, 1);
  await field.fill('');
  await page.locator('ul.table form .btn--primary').click();
  await expect(field).toHaveAttribute('aria-invalid', 'true');
  await expect(field).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(field).toHaveCount(0);
  await expect(page.locator('ul.table .table__name')).toHaveText(['Beta', 'Alpha']);
});

test('an unsaved setting floats the save bar; Discard puts back exactly what was loaded', async ({ page }) => {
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
const asksBeforeLeaving = (page: Page): Promise<boolean> =>
  page.evaluate(() => {
    const ev = new Event('beforeunload', { cancelable: true });
    window.dispatchEvent(ev);
    return ev.defaultPrevented;
  });

test('a successful save clears both the unsaved badge and the leave warning', async ({ page }) => {
  await page.goto('/settings/general');
  await page.locator('#g-page').fill('20');
  const bar = page.locator('.savebar');
  await bar.getByRole('button', { name: '保存', exact: true }).click();
  await expect(bar).not.toHaveClass(/is-dirty/);
  await expect(page.locator('.navitem__mark')).toHaveCount(0);
  expect(await asksBeforeLeaving(page)).toBe(false);
  await page.reload();
  await expect(page.locator('#g-page')).toHaveValue('20');
});

test('unsaved settings wait while another section is used, and the navigation says which section has them', async ({ page }) => {
  await page.goto('/settings/general');
  const general = page.locator('a.navitem[href="/settings/general"]');
  const mark = general.locator('.navitem__mark');
  await expect(mark).toHaveCount(0);
  expect(await asksBeforeLeaving(page)).toBe(false);
  await page.locator('#g-page').fill('20');
  await expect(mark).toHaveText('未保存');
  expect(await asksBeforeLeaving(page)).toBe(true);

  await page.locator('a.navitem[href="/settings/folders"]').click();
  await expect(page.locator('#new-folder')).toBeVisible();
  await expect(mark).toHaveText('未保存');
  await general.click();
  await expect(page.locator('#g-page')).toHaveValue('20');
  await expect(page.locator('.savebar')).toHaveClass(/is-dirty/);

  await page.locator('.savebar').getByRole('button', { name: '放弃修改' }).click();
  await expect(page.locator('#g-page')).toHaveValue('50');
  await expect(mark).toHaveCount(0);
  expect(await asksBeforeLeaving(page)).toBe(false);
});

test('the password of a proxy is removed only when that is asked for; an empty box keeps it', async ({ page }) => {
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
  const clearBox = await clear.boundingBox();
  expect(clearBox).not.toBeNull();
  const width = clearBox?.width ?? 0;
  expect(width).toBeGreaterThan(0);
  await clear.click();
  // the same button, as wide as before, now takes the request back; nothing was sent yet
  const undo = page.getByRole('button', { name: '撤销' });
  await expect(undo).toBeFocused();
  const undoBox = await undo.boundingBox();
  expect(undoBox).not.toBeNull();
  expect(undoBox?.width ?? 0).toBeCloseTo(width, 1);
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

test('clearing a password field error preserves the current sign-in message', async ({ page }) => {
  await page.context().clearCookies();
  await page.goto('/');
  await page.locator('#l-user').fill(USER);
  const password = page.locator('#l-pass');
  await password.fill('wrong');
  await password.press('Enter');
  await expect(password).toHaveAttribute('aria-describedby', 'login-err');
  await password.fill('');
  await password.blur();
  await expect(password).toHaveAttribute('aria-describedby', /l-pass-error/);
  await password.fill(PASSWORD);
  await expect(password).toHaveAttribute('aria-describedby', 'login-err');
});

test('signing out shows the sign-in page; signing in returns to the page one was on, without the unsaved settings', async ({ page }) => {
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
