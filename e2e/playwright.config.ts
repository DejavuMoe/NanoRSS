// Browser tests against a real NanoRSS binary. Every test starts its own instance (fixtures.ts), so they run in
// parallel and in any order:
//   pnpm exec playwright test --project=chromium   (or firefox, webkit; all three without --project)
// NANORSS_BIN names the binary (default ../target/debug/nanorss). Nothing leaves the machine.
import { defineConfig, devices } from '@playwright/test';

const desktop = { viewport: { width: 1360, height: 820 } };

export default defineConfig({
  testDir: './tests',
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: 0,
  timeout: 30_000,
  expect: { timeout: 7_000 },
  reporter: process.env.CI ? [['list'], ['github'], ['html', { open: 'never' }]] : [['list'], ['html', { open: 'never' }]],
  use: {
    // the interface follows the browser's language; the tests name controls in Chinese
    locale: 'zh-CN',
    trace: 'retain-on-failure',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'], ...desktop } },
    { name: 'firefox', use: { ...devices['Desktop Firefox'], ...desktop } },
    { name: 'webkit', use: { ...devices['Desktop Safari'], ...desktop } },
  ],
});
