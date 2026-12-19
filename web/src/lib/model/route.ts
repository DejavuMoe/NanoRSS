// Paths of the reader and what a link click does. Pure: no runes, no DOM (see ./purity.test.ts).

export type Params = Record<string, string>;

/** Match `/feed/:id` style patterns. Returns params or null; a segment that is not valid percent-encoding does not match. */
export function match(pattern: string, path: string): Params | null {
  const want = pattern.split('/').filter(Boolean);
  const got = path.split('/').filter(Boolean);
  if (want.length !== got.length) return null;
  const params: Params = {};
  for (let i = 0; i < want.length; i++) {
    const w = want[i]!;
    const g = got[i]!;
    if (w.startsWith(':')) {
      try {
        params[w.slice(1)] = decodeURIComponent(g);
      } catch {
        return null;
      }
    } else if (w !== g) return null;
  }
  return params;
}

/** A positive whole number written as one (`/feed/12`), or null (`/feed/abc`, `/feed/1e3`, `/feed/0`). */
export function positiveId(s: string | null | undefined): number | null {
  if (!s || !/^\d+$/.test(s)) return null;
  const n = Number(s);
  return n > 0 && Number.isSafeInteger(n) ? n : null;
}

/**
 * What a click on a same-origin link to `to` does while the page is at `at`: `navigate` to another page or query,
 * `none` for the page that is already open, `browser` for a jump to an anchor of it (the browser scrolls there).
 */
export function linkAction(to: { pathname: string; search: string; hash: string }, at: { pathname: string; search: string; hash: string }): 'navigate' | 'none' | 'browser' {
  if (to.pathname + to.search !== at.pathname + at.search) return 'navigate';
  return to.hash && to.hash !== at.hash ? 'browser' : 'none';
}

export type SettingsRoute = { is: 'index' } | { is: 'section'; slug: string } | { is: 'invalid' };

/** Strictly match `/settings` or `/settings/:slug` against known section slugs; reject extra path segments. */
export function settingsRoute(path: string, slugs: readonly string[]): SettingsRoute {
  if (match('/settings', path)) return { is: 'index' };
  const m = match('/settings/:slug', path);
  if (m && slugs.includes(m.slug!)) return { is: 'section', slug: m.slug! };
  return { is: 'invalid' };
}
