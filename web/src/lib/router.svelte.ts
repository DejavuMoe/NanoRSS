// Minimal history router (docs/design.md §10.2): pattern matching, params, same-origin <a>
// interception. On phones the settings levels (index → section) slide by depth with a
// directional view transition.

import { tick } from 'svelte';
import { linkAction } from './model/route.ts';

export { match, type Params } from './model/route.ts';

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
  revision = $state(0);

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
    // a jump to an anchor of the page that is open is the browser's (it scrolls, and keeps the history right)
    const what = linkAction(a, location);
    if (what === 'browser') return;
    e.preventDefault();
    if (what === 'navigate') this.navigate(a.pathname + a.search + a.hash);
  }
}

export const router = new Router();
