// Every test gets a NanoRSS of its own: a fresh data directory on a free port, an account made through the API and
// already signed in in the browser. Nothing is shared between tests, so they run in parallel and in any order.
// The feeds come from a made-up web on this machine (lib/origin.ts), one per worker.
import { test as base, expect } from '@playwright/test';
import path from 'node:path';
import { Api, type Instance, startInstance } from './lib/instance.ts';
import { type FixedKey, type Origin, startOrigin } from './lib/origin.ts';

export const USER = 'e2e';
export const PASSWORD = 'correct-horse-battery-9';
const BIN = path.resolve(process.env.NANORSS_BIN ?? path.join(import.meta.dirname, '../target/debug/nanorss'));

export interface App extends Instance {
  /** Signed in as USER, unless the test asked for no account. */
  api: Api;
  origin: Origin;
  /** Subscribe to one of the fixed feeds through the API (it is fetched before this returns). */
  subscribe(key: FixedKey): Promise<{ id: number }>;
}

interface Options {
  /** Make the account and sign in before the test (default). Off: the instance still waits for its setup. */
  account: boolean;
}

export const test = base.extend<Options & { app: App }, { origin: Origin }>({
  account: [true, { option: true }],
  origin: [
    async ({}, use) => {
      const origin = await startOrigin();
      await use(origin);
      await origin.close();
    },
    { scope: 'worker' },
  ],
  app: async ({ origin, account }, use, info) => {
    const instance = await startInstance({ bin: BIN, allowPorts: [origin.port] });
    const api = new Api(instance.base);
    if (account) await api.setup(instance.setupToken, USER, PASSWORD);
    const subscribe = (key: FixedKey): Promise<{ id: number }> => api.post('/feeds', { url: origin.fixed(key) });
    await use({ ...instance, api, origin, subscribe });
    const code = await instance.stop();
    if (info.status !== info.expectedStatus) await info.attach('server output', { body: instance.output() });
    expect(code, 'the server exits cleanly').toBe(0);
  },
  baseURL: async ({ app }, use) => use(app.base),
  context: async ({ context, app, account }, use) => {
    if (account) {
      const [name, value] = app.api.cookie.split('=');
      await context.addCookies([{ name, value, url: app.base, httpOnly: true, sameSite: 'Strict' }]);
    }
    await use(context);
  },
  page: async ({ page }, use) => {
    const errors: string[] = [];
    page.on('pageerror', (e) => errors.push(e.message));
    await use(page);
    expect(errors, 'nothing threw in the page').toEqual([]);
  },
});

export { expect };
