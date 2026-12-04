# Browser and load tests

Two kinds of tests run a real NanoRSS binary here, and both are part of the required `ci-ok` check:

- **Browser tests** (`tests/`): Playwright in Chromium, Firefox and WebKit, the flows that were checked by hand
  before a release: setup, adding a feed, reading with the keyboard, the bars that stay outside what scrolls, forms
  that answer the first press, folder order and renaming, the save bar, unsaved settings that wait for their
  section, clearing a proxy's password, phone width, signing out and in.
- **Load and memory** (`load/memory.ts`): a day of use in about a minute against one instance, with its memory
  read from `/proc` throughout. `load/runs.ts` runs it three times and fails when the median is above the budgets
  in `docs/design.md` §1.3: one run's peak varies by a MiB or two with the allocator.

Everything is made up and nothing leaves the machine: `lib/origin.ts` serves the feeds, article pages, icons and
images, `lib/instance.ts` starts NanoRSS on a free port with an empty data directory. This package is separate from
`web/` (its own lockfile), so the application's dependencies are not touched.

## Locally (Linux)

```sh
mise run e2e                          # all three engines on the debug binary
mise run e2e -- --project=chromium    # one engine
mise run load                         # the static binary CI measures, against the budgets
```

`mise run e2e` installs nothing system-wide; the first time, `pnpm -C e2e exec playwright install --with-deps
chromium` (or `firefox`, `webkit`) fetches the browser. `NANORSS_BIN` names another binary for either.

Every test starts its own instance (`fixtures.ts`), so the tests run in parallel, in any order, and one can run
alone (`--grep`). A failing test attaches the server's output to its report (`playwright-report/`).

The load run prints one line per phase (resident set, peak, threads) and the settled figures at the end; `LOAD_OUT`
writes them as JSON. Its variables are listed at the top of `load/memory.ts`: `LOAD_CPUS=0-3` pins the server to
four CPUs as on a CI runner, `LOAD_FEEDS` changes the size, `LOAD_PROXY=none` fetches directly.

## Writing a browser test

- Ask for `page` (signed in, an empty reader) and `app` (the instance: `app.api`, `app.subscribe('a')`). A test
  that needs no account uses `test.use({ account: false })` and gets `app.setupToken`.
- Seed through the API, then assert through the page. A test does not depend on another one.
- Name controls the way a user finds them (a role and its name, a label) and by `id` where the application has one.
  The interface is in Chinese here (`locale: 'zh-CN'`).
- Assert what the user would see, and geometry only where geometry is the point (a bar that must not scroll).
- An uncaught error on the page fails the test, and so does a server that does not exit cleanly.
