# Browser tests

Playwright drives a real NanoRSS binary in Chromium, Firefox and WebKit. The tests are the flows that are otherwise
checked by hand before a release: setup, adding a feed, reading with the keyboard, the bars that stay outside what
scrolls, forms that answer the first press, folder order and renaming, the save bar, unsaved settings that wait for
their section, clearing a proxy's password, phone width, signing out and in.

They are not part of the required checks. The `Browsers` workflow runs them on demand (Actions → Browsers → Run
workflow) and by itself when `e2e/` or the workflow changes.

## Locally (Linux)

```sh
mise run web-build && cargo build --locked
cd e2e
pnpm install --frozen-lockfile
pnpm exec playwright install --with-deps chromium     # or firefox, webkit
pnpm exec playwright test --project=chromium
```

One invocation is one engine on one fresh instance: `global-setup.ts` starts a server of synthetic feeds on
127.0.0.1:8099 and `target/debug/nanorss` on 127.0.0.1:8080 with an empty data directory under the system's temporary
directory, and stops both afterwards. Port 8080 has to be free. `NANORSS_BIN` names another binary.

Everything is made up and nothing leaves the machine. This package is separate from `web/` (its own lockfile), so
the application's dependencies are not touched.

## Writing a test

- The tests in `tests/app.spec.ts` share one page and run in order; each builds on what the one before left.
- Name controls the way a user finds them (a role and its name, a label) and by `id` where the application has one.
  The interface is in Chinese here (`locale: 'zh-CN'`).
- Assert what the user would see, and geometry only where geometry is the point (a bar that must not scroll).
