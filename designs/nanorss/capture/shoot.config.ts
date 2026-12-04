// Screenshots of the baseline prototype, state by state, at the same sizes and themes as the capture of the
// product, for `pfui.py compare out/proto/<size>-<theme> out/shots/<size>-<theme>`.
//   pnpm -C e2e exec playwright test -c ../designs/nanorss/capture/shoot.config.ts
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '.',
  testMatch: 'shoot.spec.ts',
  workers: 1,
  timeout: 600_000,
  reporter: [['list']],
  webServer: {
    command: 'python3 -m http.server 8777 --bind 127.0.0.1 --directory ..',
    url: 'http://127.0.0.1:8777/index.html',
    reuseExistingServer: false,
  },
  use: { ...devices['Desktop Chrome'], baseURL: 'http://127.0.0.1:8777', locale: 'zh-CN', timezoneId: 'Asia/Shanghai' },
});
