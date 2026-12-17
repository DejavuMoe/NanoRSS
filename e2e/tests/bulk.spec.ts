// The bulk bar on the subscriptions page says the result of what it did in its own text. A result used to come out
// as "操作失败：Illegal invocation": the change was made, then saying so threw (the browser's setTimeout was called
// as a method of another object).
import { expect, test } from '../fixtures.ts';

test('pausing picked subscriptions says how many were paused, not a failure', async ({ page, app }) => {
  await app.subscribe('a');
  await page.goto('/settings/feeds');
  await page.getByRole('checkbox', { name: '选择 Local First Weekly' }).check();
  const bar = page.getByRole('region', { name: '批量操作' });
  const answered = page.waitForResponse((r) => r.request().method() === 'PATCH' && r.url().endsWith('/api/v1/feeds/bulk'));
  await bar.getByRole('button', { name: '停用抓取' }).click();
  expect((await answered).ok()).toBe(true);
  await expect(bar).toContainText('已停用 1 个订阅');
  await expect(bar).not.toContainText('操作失败');
  await expect(bar.getByRole('button', { name: '恢复抓取' })).toBeEnabled();
});
