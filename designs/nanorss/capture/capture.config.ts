// Captures the running product, state by state, for the baseline prototype (designs/nanorss) and for sync.
//   pnpm -C e2e exec playwright test -c ../designs/nanorss/capture/capture.config.ts
// Writes designs/nanorss/capture/out/ (gitignored): <state>.json with the rendered DOM, and screenshots in
// shots/<size>-<theme>/<state>.png. build.mjs turns the JSON into the prototype pages.
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '.',
  testMatch: 'capture.spec.ts',
  globalSetup: './setup.ts',
  fullyParallel: false,
  workers: 1,
  retries: 0,
  timeout: 600_000,
  expect: { timeout: 10_000 },
  reporter: [['list']],
  use: {
    baseURL: 'http://localhost:8080',
    locale: 'zh-CN',
    timezoneId: 'Asia/Shanghai',
    ...devices['Desktop Chrome'],
    viewport: { width: 1360, height: 820 },
    actionTimeout: 10_000,
  },
});
