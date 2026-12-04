// First start: the one-time token the server printed makes the first account.
import { expect, test, PASSWORD, USER } from '../fixtures.ts';

test.use({ account: false });

test('setup creates the first account and opens an empty reader', async ({ page, app }) => {
  await page.goto('/');
  await page.locator('#s-token').fill(app.setupToken);
  await page.locator('#s-user').fill(USER);
  await page.locator('#s-pass').fill(PASSWORD);
  await page.getByRole('button', { name: '创建账户' }).click();
  await expect(page.locator('.reader')).toBeVisible();
  await expect(page.getByText('还没有订阅')).toBeVisible();
});
