// Browser tests against a real NanoRSS binary. One invocation is one browser on one fresh instance:
//   pnpm exec playwright test --project=chromium   (or firefox, webkit)
// global-setup.ts starts the instance and a server of synthetic feeds; nothing leaves the machine.
import { defineConfig, devices } from '@playwright/test';

const desktop = { viewport: { width: 1360, height: 820 } };

export default defineConfig({
  testDir: './tests',
  globalSetup: './global-setup.ts',
  // the tests share one instance and build on each other's data
  fullyParallel: false,
  workers: 1,
  retries: 0,
  timeout: 30_000,
  expect: { timeout: 7_000 },
  reporter: [['list'], ['html', { open: 'never' }]],
  use: {
    // the server checks the Origin of every change against its base URL
    baseURL: 'http://localhost:8080',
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
