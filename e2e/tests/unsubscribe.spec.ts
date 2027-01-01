// Unsubscribing on the subscriptions page: the first press asks in place, the confirming press reaches the server.
// Every arming on the settings pages used to be undone as soon as it happened (the section's effect tracked the
// arm), so Confirm never appeared and nothing was sent.
import { expect, test } from '../fixtures.ts';

const TITLE = 'Local First Weekly';
// Confirm ignores presses within 400 ms of arming
const GUARD = 600;

test('unsubscribing picked subscriptions asks once, then removes them', async ({ page, app }) => {
  await app.subscribe('a');
  await page.goto('/settings/feeds');
  await page.getByRole('checkbox', { name: `选择 ${TITLE}` }).check();
  const bar = page.getByRole('region', { name: '批量操作' });
  await bar.getByRole('button', { name: '退订', exact: true }).click();
  const go = bar.getByRole('button', { name: '确认退订' });
  await expect(go).toBeVisible();
  await page.waitForTimeout(GUARD);
  const answered = page.waitForResponse((r) => r.request().method() === 'POST' && r.url().endsWith('/api/v1/feeds/bulk/delete'));
  await go.click();
  expect((await answered).ok()).toBe(true);
  await expect(page.getByRole('checkbox', { name: `选择 ${TITLE}` })).toHaveCount(0);
  expect(await app.api.get<unknown[]>('/feeds')).toEqual([]);
});

test('unsubscribing one subscription from its editor removes it', async ({ page, app }) => {
  await app.subscribe('a');
  await page.goto('/settings/feeds');
  await page.getByRole('button', { name: `编辑 ${TITLE}` }).click();
  const form = page.locator('form.table__edit');
  const unsubscribe = form.getByRole('button', { name: '退订', exact: true });
  await unsubscribe.click();
  await expect(form.getByRole('group', { name: '确认退订' }).getByRole('button', { name: '取消' })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(unsubscribe).toBeFocused();
  await unsubscribe.click();
  const go = form.getByRole('button', { name: '确认退订' });
  await expect(go).toBeVisible();
  await page.waitForTimeout(GUARD);
  const answered = page.waitForResponse((r) => r.request().method() === 'DELETE' && /\/api\/v1\/feeds\/\d+$/.test(r.url()));
  await go.click();
  expect((await answered).ok()).toBe(true);
  await expect(form).toHaveCount(0);
  expect(await app.api.get<unknown[]>('/feeds')).toEqual([]);
});
