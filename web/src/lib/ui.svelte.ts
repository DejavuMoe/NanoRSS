// Page-wide interaction helpers: announcements, confirming in place, results said in place, toasts (only for
// results that have no place on screen), tooltips (replacing native title) and transient scrollbars.

import { tr } from './i18n.svelte';

export const POPOVER = typeof HTMLElement !== 'undefined' && Object.hasOwn(HTMLElement.prototype, 'popover');
export const MOD = /Mac|iPhone|iPad/.test(navigator.platform || '') ? '⌘' : 'Ctrl';

/** Show or hide a popover="manual" element in the top layer (no-op without the API). */
export function topLayer(el: HTMLElement | null | undefined, on: boolean): void {
  if (!POPOVER || !el?.hasAttribute('popover')) return;
  try {
    if (on && !el.matches(':popover-open')) el.showPopover();
    if (!on && el.matches(':popover-open')) el.hidePopover();
  } catch {
    // detached
  }
}

/** One polite live region exists from page load; ariaNotify() where available. */
export function announce(text: string, delay = 30): void {
  const a = document.getElementById('announcer');
  if (!a) return;
  a.textContent = '';
  setTimeout(() => {
    const d = document as Document & { ariaNotify?: (t: string) => void };
    if (typeof d.ariaNotify === 'function') d.ariaNotify(text);
    else a.textContent = text;
  }, delay);
}

/* ---------- media queries ---------- */

// One listener per query, for as long as the page lives. Reading `.current` follows the query.
const queries = new Map<string, { current: boolean }>();
export function media(query: string): { readonly current: boolean } {
  let q = queries.get(query);
  if (!q) {
    const m = matchMedia(query);
    const now = $state({ current: m.matches });
    m.addEventListener('change', () => (now.current = m.matches));
    queries.set(query, (q = now));
  }
  return q;
}

/* ---------- toasts ---------- */

export interface Toast {
  id: number;
  text: string;
  action?: { label: string; run: () => void };
  leaving?: boolean;
}
let seq = 0;
export const toasts = $state<Toast[]>([]);
export function toast(text: string, action?: Toast['action']): void {
  toasts.push({ id: ++seq, text, action });
  announce(text);
}
export function dropToast(id: number): void {
  const t = toasts.find((x) => x.id === id);
  if (t) t.leaving = true;
}
export function removeToast(id: number): void {
  const i = toasts.findIndex((x) => x.id === id);
  if (i >= 0) toasts.splice(i, 1);
}

/* ---------- confirm in place ---------- */

/*
 * Everything that asks "are you sure" asks in one way, in place: the first press arms the control and Cancel +
 * Confirm appear in the same spot; the second press runs it. Esc, Cancel or a press anywhere else puts it back.
 * Focus moves to Cancel, never to Confirm, and Confirm ignores presses within GUARD of arming, so neither a
 * double click nor a held Enter can confirm. One control is armed at a time.
 */
const GUARD = 400;
class Arm {
  key = $state<string | null>(null);
  private at = 0;
  set(key: string): void {
    this.key = key;
    this.at = Date.now();
  }
  clear(): void {
    this.key = null;
  }
  is(key: string): boolean {
    return this.key === key;
  }
  /** False while the press that armed the control could still be the one confirming it. */
  ready(): boolean {
    return Date.now() - this.at >= GUARD;
  }
}
export const arm = new Arm();

/** On the armed controls: focus Cancel; Esc (back to `refocus`) or a press outside `root` disarms. */
export function armed(
  node: HTMLElement,
  opts: { root?: () => HTMLElement | null | undefined; refocus?: () => void; running?: () => boolean } = {},
): { destroy: () => void } {
  node.querySelector<HTMLElement>('.arm__cancel')?.focus();
  const down = (ev: Event): void => {
    // while the confirmed action runs, the control stays as it is: its busy state has to remain visible
    if (!opts.running?.() && !(opts.root?.() ?? node).contains(ev.target as Node)) arm.clear();
  };
  const key = (ev: KeyboardEvent): void => {
    if (ev.key === 'Escape') {
      ev.preventDefault();
      ev.stopImmediatePropagation();
      arm.clear();
      opts.refocus?.();
    } else if (ev.repeat && (ev.target as Element | null)?.classList?.contains('arm__go')) ev.preventDefault();
  };
  document.addEventListener('pointerdown', down, true);
  document.addEventListener('keydown', key, true);
  return {
    destroy() {
      document.removeEventListener('pointerdown', down, true);
      document.removeEventListener('keydown', key, true);
    },
  };
}

/* ---------- results said in place ---------- */

/** A short result shown where the action was taken (a row, a header line), then gone. Not a toast. */
export const flashes = $state<Record<string, string>>({});
export function flash(key: string, text: string, ms = 4000): void {
  flashes[key] = text;
  announce(text);
  setTimeout(() => {
    if (flashes[key] === text) delete flashes[key];
  }, ms);
}

/* ---------- placement ---------- */

/** Place a fixed popover under (or, without room, above) its anchor; right-aligned unless `left`. */
export function place(pop: HTMLElement, anchor: Element, opts: { left?: boolean; gap?: number; minWidth?: boolean } = {}): void {
  const r = anchor.getBoundingClientRect();
  const vw = document.documentElement.clientWidth;
  const vh = document.documentElement.clientHeight;
  const gap = opts.gap ?? 6;
  const edge = 8;
  if (opts.minWidth) pop.style.minWidth = `${r.width}px`;
  const below = vh - r.bottom - gap - edge;
  const above = r.top - gap - edge;
  const up = pop.scrollHeight > below && above > below;
  if (opts.minWidth) pop.style.maxHeight = `${Math.max(120, up ? above : below)}px`;
  const h = pop.offsetHeight;
  const w = pop.offsetWidth;
  pop.style.top = `${up ? r.top - gap - h : r.bottom + gap}px`;
  const x = opts.left ? r.left : r.right - w;
  pop.style.left = `${Math.max(edge, Math.min(x, vw - w - edge))}px`;
  pop.classList.toggle('is-up', up);
}

/* ---------- tooltips: replace native title; show the name and the shortcut ---------- */

let tipEl: HTMLDivElement | null = null;
let tipTimer = 0;
let tipOut = 0;
let tipFor: Element | null = null;

function keysHtml(k: string): string {
  const esc = (s: string): string => s.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`);
  return (k === '?' ? ['?'] : k.split('+')).map((x) => `<kbd>${esc(x)}</kbd>`).join('');
}
function tipShow(el: HTMLElement): void {
  if (!el.isConnected) return;
  if (!tipEl) {
    tipEl = document.createElement('div');
    tipEl.className = 'tip';
    tipEl.setAttribute('aria-hidden', 'true');
    if (POPOVER) tipEl.setAttribute('popover', 'manual');
    tipEl.addEventListener('pointerenter', () => clearTimeout(tipOut));
    tipEl.addEventListener('pointerleave', (ev) => {
      if (!tipFor?.contains(ev.relatedTarget as Node)) tipSoon();
    });
  }
  if (tipEl.parentNode !== document.body) document.body.appendChild(tipEl);
  const k = el.dataset.tipKey;
  tipEl.textContent = '';
  const name = document.createElement('span');
  name.textContent = el.dataset.tip ?? '';
  tipEl.append(name);
  if (k) {
    const keys = document.createElement('span');
    keys.className = 'tip__keys';
    keys.innerHTML = keysHtml(k);
    tipEl.append(keys);
  }
  tipEl.hidden = false;
  topLayer(tipEl, false);
  topLayer(tipEl, true);
  const r = el.getBoundingClientRect();
  const w = tipEl.offsetWidth;
  const h = tipEl.offsetHeight;
  let top = r.bottom + 6;
  if (top + h > document.documentElement.clientHeight - 4) top = r.top - 6 - h;
  tipEl.style.top = `${top}px`;
  tipEl.style.left = `${Math.max(6, Math.min(r.left + r.width / 2 - w / 2, document.documentElement.clientWidth - w - 6))}px`;
  tipFor = el;
}
const tipOpen = (): boolean => !!tipEl && (POPOVER ? tipEl.matches(':popover-open') : !tipEl.hidden);
function tipSoon(): void {
  clearTimeout(tipOut);
  tipOut = window.setTimeout(tipHide, 300);
}
export function tipHide(): void {
  clearTimeout(tipTimer);
  clearTimeout(tipOut);
  tipFor = null;
  if (tipEl) {
    topLayer(tipEl, false);
    if (!POPOVER) tipEl.hidden = true;
  }
}
function tipLater(el: HTMLElement | null): void {
  tipHide();
  if (!el || (el as HTMLButtonElement).disabled || document.querySelector('.dd-menu:popover-open')) return;
  tipTimer = window.setTimeout(() => tipShow(el), 450);
  tipFor = el;
}

/* truncated single-line text gets its full text as a tooltip on the control that owns it */
const TRUNC = '.listbar__status .status, .listbar__title h1, .table__row--feed .table__name, .table__title--one .table__name, .member__name, .arm__note, .navitem__name, .entry__feed, .pager__title, .srow__url, .dd__value, .palette__text, .dd-menu__label';
function markTruncated(el: HTMLElement): void {
  const t = el.closest<HTMLElement>(TRUNC);
  if (!t) return;
  const host = t.closest<HTMLElement>('a, button, [role="option"]') ?? t;
  if (host.hasAttribute('data-tip') && !host.hasAttribute('data-tip-auto')) return;
  if (t.scrollWidth > t.clientWidth + 1) {
    host.dataset.tip = t.textContent?.trim() ?? '';
    host.dataset.tipAuto = '';
  } else if (host.hasAttribute('data-tip-auto')) {
    delete host.dataset.tip;
    delete host.dataset.tipAuto;
  }
}

let installed = false;
export function installUi(): void {
  if (installed) return;
  installed = true;
  document.addEventListener('pointerover', (ev) => {
    if (ev.pointerType === 'touch') return;
    const target = ev.target as HTMLElement;
    if (tipEl?.contains(target)) return;
    if (target.closest) {
      const t = target.closest<HTMLElement>(TRUNC);
      if (t) markTruncated(t);
    }
    const el = target.closest?.<HTMLElement>('[data-tip]') ?? null;
    if (el && el === tipFor) {
      clearTimeout(tipOut);
      return;
    }
    if (!el && tipOpen()) return tipSoon();
    if (el !== tipFor) tipLater(el);
  });
  document.addEventListener('pointerout', (ev) => {
    const el = (ev.target as HTMLElement).closest?.('[data-tip]');
    if (!el || el.contains(ev.relatedTarget as Node)) return;
    if (tipOpen() && tipEl!.contains(ev.relatedTarget as Node)) return;
    if (tipOpen()) tipSoon();
    else tipHide();
  });
  document.addEventListener('focusin', (ev) => {
    const el = (ev.target as HTMLElement).closest?.<HTMLElement>('[data-tip]') ?? null;
    if (el?.matches(':focus-visible')) tipLater(el);
    else tipHide();
  });
  document.addEventListener('pointerdown', tipHide, true);
  // A visible tooltip is dismissed by Esc without moving focus, and nothing else happens.
  document.addEventListener(
    'keydown',
    (ev) => {
      if (ev.key === 'Escape' && tipOpen()) {
        ev.preventDefault();
        ev.stopImmediatePropagation();
        tipHide();
      }
    },
    true,
  );
  // Overlay scrollbars: a pane shows its thumb while it scrolls.
  window.addEventListener(
    'scroll',
    (ev) => {
      const sc = (ev.target === document ? document.documentElement : ev.target) as HTMLElement & { sbTimer?: number };
      if (sc?.classList) {
        sc.classList.add('is-scrolling');
        clearTimeout(sc.sbTimer);
        sc.sbTimer = window.setTimeout(() => sc.classList.remove('is-scrolling'), 900);
      }
      tipHide();
    },
    true,
  );
  // A folder opening or closing changes the sidebar's height on every frame: while it moves the sidebar keeps its
  // thumb hidden (.is-folding), so the thumb shows once at its final size instead of shrinking under the pointer.
  const folding = (ev: TransitionEvent, by: number): void => {
    const el = ev.target as Element;
    if (!/^(block-size|height)$/.test(ev.propertyName) || !el.matches?.('.navlist--children')) return;
    const sc = el.closest('.pane--nav') as (HTMLElement & { foldRuns?: number }) | null;
    if (!sc) return;
    sc.foldRuns = Math.max(0, (sc.foldRuns ?? 0) + by);
    sc.classList.toggle('is-folding', sc.foldRuns > 0);
  };
  document.addEventListener('transitionrun', (ev) => folding(ev, 1));
  document.addEventListener('transitionend', (ev) => folding(ev, -1));
  document.addEventListener('transitioncancel', (ev) => folding(ev, -1));
  window.addEventListener('resize', tipHide);
  const box = document.getElementById('announcer');
  box?.setAttribute('aria-label', tr('通知'));
}

/** Run done() once the element's transitions (backdrop included) finish, or after a cap. */
export function settle(n: Element, done: () => void): void {
  const list = n.getAnimations?.({ subtree: true }) ?? [];
  let over = false;
  const end = (): void => {
    if (!over) {
      over = true;
      done();
    }
  };
  if (!list.length) return end();
  void Promise.all(list.map((a) => a.finished.catch(() => undefined))).then(end);
  setTimeout(end, 600);
}
