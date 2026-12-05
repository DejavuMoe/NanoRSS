// Minimal history router (docs/design.md §10.2): pattern matching, params, same-origin <a>
// interception. On phones the settings levels (index → section) slide by depth with a
// directional view transition.

import { tick } from 'svelte';

export type Params = Record<string, string>;

/** Paths served by the backend that must trigger a full page load. */
const SERVER_PREFIXES = ['/api/', '/p/', '/healthz', '/i18n/'];

export const phone = (): boolean => matchMedia('(width < 48em)').matches;
const depth = (p: string): number => (p === '/settings' ? 1 : p.startsWith('/settings/') ? 2 : 0);
type VT = { types?: Set<string> };
const VT_TYPES = typeof ViewTransition === 'function' && 'types' in (ViewTransition.prototype as VT);

class Router {
  path = $state(location.pathname);
  search = $state(location.search);
  /** Path before the latest navigation (for focus placement). */
  from = '';
  revision = 0;

  constructor() {
    window.addEventListener('popstate', () => this.go(location.pathname, () => undefined));
    document.addEventListener('click', (e) => this.onClick(e));
  }

  get query(): URLSearchParams {
    return new URLSearchParams(this.search);
  }

  navigate(to: string, opts: { replace?: boolean } = {}): void {
    this.go(new URL(to, location.href).pathname, () => {
      if (opts.replace) history.replaceState(null, '', to);
      else history.pushState(null, '', to);
    });
  }

  private go(target: string, write: () => void): void {
    const before = this.path;
    const run = async (): Promise<void> => {
      write();
      this.from = before;
      this.revision++;
      this.path = location.pathname;
      this.search = location.search;
      await tick();
    };
    const a = depth(before);
    const b = depth(target);
    if (a === b || !phone() || !VT_TYPES || document.visibilityState !== 'visible') {
      void run();
      return;
    }
    try {
      document.startViewTransition({ update: run, types: [b > a ? 'forward' : 'backward'] });
    } catch {
      void run();
    }
  }

  private onClick(e: MouseEvent): void {
    if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    const a = (e.target as Element | null)?.closest('a');
    if (!a || a.target || a.hasAttribute('download') || a.origin !== location.origin) return;
    if (SERVER_PREFIXES.some((p) => a.pathname.startsWith(p))) return;
    e.preventDefault();
    if (a.pathname + a.search === location.pathname + location.search) return;
    this.navigate(a.pathname + a.search + a.hash);
  }
}

/** Match `/feed/:id` style patterns. Returns params or null. */
export function match(pattern: string, path: string): Params | null {
  const want = pattern.split('/').filter(Boolean);
  const got = path.split('/').filter(Boolean);
  if (want.length !== got.length) return null;
  const params: Params = {};
  for (let i = 0; i < want.length; i++) {
    const w = want[i]!;
    const g = got[i]!;
    if (w.startsWith(':')) params[w.slice(1)] = decodeURIComponent(g);
    else if (w !== g) return null;
  }
  return params;
}

export const router = new Router();
