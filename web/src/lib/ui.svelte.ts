// Page-wide interaction helpers: announcements, confirming in place, results said in place, toasts (only for
// results that have no place on screen), tooltips (replacing native title) and transient scrollbars.

import { i18n, tr } from './i18n.svelte';
import { createArm } from './model/arm.ts';
import { flasher } from './model/flash.ts';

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

/** One polite live region exists from page load; ariaNotify() where available. A newer message replaces one still waiting. */
let announcing = 0;
export function announce(text: string, delay = 30): void {
  const a = document.getElementById('announcer');
  if (!a) return;
  a.textContent = '';
  clearTimeout(announcing);
  announcing = window.setTimeout(() => {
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
  /** The column the action came from (a pane, the settings page, a dialog): the toast is centred on it. */
  from?: { left: number; width: number };
}
let seq = 0;
export const toasts = $state<Toast[]>([]);
/** The column the user last pressed or focused something in. */
let lastColumn: WeakRef<HTMLElement> | undefined;
const COLUMN = 'dialog[open], .pane, .settings__main';
if (typeof document !== 'undefined') {
  const note = (ev: Event): void => {
    const c = (ev.target as Element | null)?.closest?.<HTMLElement>(COLUMN);
    if (c) lastColumn = new WeakRef(c);
  };
  document.addEventListener('pointerdown', note, true);
  document.addEventListener('focusin', note, true);
}
export function toast(text: string, action?: Toast['action']): void {
  const column = lastColumn?.deref();
  const c = column?.isConnected ? column.getBoundingClientRect() : null;
  toasts.push({ id: ++seq, text, action, from: c && c.width ? { left: c.left, width: c.width } : undefined });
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

// The states and transitions are in ./model/arm.ts: idle, armed (Cancel + Confirm in place), running.
export const arm = $state(createArm(() => Date.now(), 400));

/** True when `node` is laid out and visible (not hidden via `display: none`, `visibility: hidden`, or `inert`). */
function isVisible(node: HTMLElement): boolean {
  return node.isConnected && node.getClientRects().length > 0 && getComputedStyle(node).visibility !== 'hidden' && !node.closest('[inert]');
}

/** On the armed controls: focus Cancel; Esc (back to `refocus`) or a press outside `root` disarms. */
export function armed(
  node: HTMLElement,
  opts: { root?: () => HTMLElement | null | undefined; refocus?: () => void; running?: () => boolean } = {},
): { destroy: () => void } {
  if (isVisible(node)) node.querySelector<HTMLElement>('.arm__cancel')?.focus();
  const down = (ev: Event): void => {
    // while the confirmed action runs, the control stays as it is: its busy state has to remain visible
    if (!opts.running?.() && !arm.running() && !(opts.root?.() ?? node).contains(ev.target as Node)) arm.clear();
  };
  const key = (ev: KeyboardEvent): void => {
    if (ev.key === 'Escape') {
      // Never hijack Escape for a hidden confirmation (e.g. list pane hidden in Focus Mode or phone article view).
      if (!isVisible(node)) {
        if (!opts.running?.() && !arm.running()) arm.clear();
        return;
      }
      ev.preventDefault();
      ev.stopImmediatePropagation();
      // while the confirmed action runs, Esc changes nothing (and closes nothing behind the control either)
      if (opts.running?.() || arm.running()) return;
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
const flashing = flasher(flashes);
export function flash(key: string, text: string, ms = 4000): void {
  flashing.say(key, text, ms);
  announce(text);
}
/** Signed out: nothing said before is shown to the next session. */
export const clearFlashes = (): void => flashing.clear();

/* ---------- placement ---------- */

/** Place a fixed popover under (or, without room, above) its anchor. */
export function place(pop: HTMLElement, anchor: Element): void {
  const r = anchor.getBoundingClientRect();
  const vw = document.documentElement.clientWidth;
  const vh = document.documentElement.clientHeight;
  const gap = 4;
  const edge = 8;
  pop.style.minWidth = `${r.width}px`;
  const below = vh - r.bottom - gap - edge;
  const above = r.top - gap - edge;
  const up = pop.scrollHeight > below && above > below;
  pop.style.maxHeight = `${Math.max(120, up ? above : below)}px`;
  const h = pop.offsetHeight;
  const w = pop.offsetWidth;
  pop.style.top = `${up ? r.top - gap - h : r.bottom + gap}px`;
  pop.style.left = `${Math.max(edge, Math.min(r.left, vw - w - edge))}px`;
}

/* ---------- tooltips: replace native title; show the name and the shortcut ---------- */

type TipState =
  | { is: 'idle' }
  | { is: 'pending'; target: HTMLElement; timer: number }
  | { is: 'open'; target: HTMLElement; hideTimer: number | null };

let tipEl: HTMLDivElement | null = null;
let tip: TipState = { is: 'idle' };

const tipTarget = (): HTMLElement | null => (tip.is === 'idle' ? null : tip.target);
function tipCancelHide(): void {
  if (tip.is === 'open' && tip.hideTimer != null) {
    clearTimeout(tip.hideTimer);
    tip = { is: 'open', target: tip.target, hideTimer: null };
  }
}

function keysHtml(k: string): string {
  const esc = (s: string): string => s.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`);
  return (k === '?' ? ['?'] : k.split('+')).map((x) => `<kbd>${esc(x)}</kbd>`).join('<span class="keys__sep">+</span>');
}
function tipShow(el: HTMLElement): void {
  if (tip.is !== 'pending' || tip.target !== el) return;
  if (!el.isConnected || (el as HTMLButtonElement).disabled || document.querySelector('.dd-menu:popover-open')) {
    tip = { is: 'idle' };
    return;
  }
  if (!tipEl) {
    tipEl = document.createElement('div');
    tipEl.className = 'tip';
    tipEl.setAttribute('aria-hidden', 'true');
    if (POPOVER) tipEl.setAttribute('popover', 'manual');
    tipEl.addEventListener('pointerenter', tipCancelHide);
    tipEl.addEventListener('pointerleave', (ev) => {
      if (tip.is === 'open' && !tip.target.contains(ev.relatedTarget as Node)) tipSoon();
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
  const { top, left } = tipPlace(el, tipEl.offsetWidth, tipEl.offsetHeight);
  tipEl.style.top = `${top}px`;
  tipEl.style.left = `${left}px`;
  tip = { is: 'open', target: el, hideTimer: null };
}

/* what a tooltip must not cover: another control the pointer may be on its way to */
const CONTROL = 'button, input, select, textarea, [role="combobox"], a.iconbtn, a.act, a.btn, .searchbtn';

/**
 * Where a tooltip goes: under its control, else above, else beside it; centred on it, else aligned to one of its
 * edges. The first place that stays inside the viewport (and inside the dialog the control is in) without covering
 * another control wins; if every place covers one, the one that covers the fewest.
 */
function tipPlace(el: HTMLElement, w: number, h: number): { top: number; left: number } {
  const r = el.getBoundingClientRect();
  const vw = document.documentElement.clientWidth;
  const vh = document.documentElement.clientHeight;
  const box = el.closest('dialog')?.getBoundingClientRect() ?? { left: 0, top: 0, right: vw, bottom: vh };
  const g = 6;
  const cx = r.left + r.width / 2 - w / 2;
  const cy = r.top + r.height / 2 - h / 2;
  const spots: [number, number][] = [
    [r.bottom + g, cx],
    [r.bottom + g, r.right - w],
    [r.bottom + g, r.left],
    [r.top - g - h, cx],
    [r.top - g - h, r.right - w],
    [r.top - g - h, r.left],
    [cy, r.right + g],
    [cy, r.left - g - w],
  ];
  const inside = (t: number, l: number, b: { left: number; top: number; right: number; bottom: number }): boolean =>
    t >= b.top + 4 && l >= b.left + 4 && t + h <= b.bottom - 4 && l + w <= b.right - 4;
  const covers = (t: number, l: number): number => {
    let n = 0;
    for (const [x, y] of [
      [l + 2, t + 2],
      [l + w - 2, t + 2],
      [l + 2, t + h - 2],
      [l + w - 2, t + h - 2],
      [l + w / 2, t + h / 2],
    ] as const) {
      const hit = document
        .elementsFromPoint(x, y)
        .find((e) => !tipEl?.contains(e))
        ?.closest(CONTROL);
      if (hit && hit !== el && !hit.contains(el) && !el.contains(hit)) n++;
    }
    return n;
  };
  let best: [number, number] | null = null;
  let fewest = Infinity;
  for (const [t, l] of spots) {
    if (!inside(t, l, { left: 0, top: 0, right: vw, bottom: vh })) continue;
    const n = covers(t, l) + (inside(t, l, box) ? 0 : 0.5);
    if (n === 0) return { top: t, left: l };
    if (n < fewest) [best, fewest] = [[t, l], n];
  }
  const [t, l] = best ?? [r.bottom + g, cx];
  return { top: Math.max(4, Math.min(t, vh - h - 4)), left: Math.max(6, Math.min(l, vw - w - 6)) };
}
const tipOpen = (): boolean => tip.is === 'open' && !!tipEl && (POPOVER ? tipEl.matches(':popover-open') : !tipEl.hidden);
function tipSoon(): void {
  if (tip.is !== 'open') return tipHide();
  if (tip.hideTimer != null) clearTimeout(tip.hideTimer);
  tip = { is: 'open', target: tip.target, hideTimer: window.setTimeout(tipHide, 300) };
}
export function tipHide(): void {
  if (tip.is === 'pending') clearTimeout(tip.timer);
  else if (tip.is === 'open' && tip.hideTimer != null) clearTimeout(tip.hideTimer);
  tip = { is: 'idle' };
  if (tipEl) {
    topLayer(tipEl, false);
    if (!POPOVER) tipEl.hidden = true;
  }
}
function tipLater(el: HTMLElement | null): void {
  tipHide();
  if (!el || (el as HTMLButtonElement).disabled || document.querySelector('.dd-menu:popover-open')) return;
  tip = { is: 'pending', target: el, timer: window.setTimeout(() => tipShow(el), 450) };
}

/* truncated single-line text gets its full text as a tooltip on the control that owns it */
const TRUNC = '.listhead__status .status, .listbar__title h1, .table__row--feed .table__name, .table__title--one .table__name, .member__name, .arm__note, .navitem__name, .entry__feed, .pager__title, .srow__url, .dd__value, .palette__text, .dd-menu__label';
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
    const cur = tipTarget();
    if (el && el === cur) {
      tipCancelHide();
      return;
    }
    if (!el && tipOpen()) return tipSoon();
    if (el !== cur) tipLater(el);
  });
  document.addEventListener('pointerout', (ev) => {
    const el = (ev.target as HTMLElement).closest?.('[data-tip]');
    if (!el || el.contains(ev.relatedTarget as Node)) return;
    if (tipOpen() && tipEl!.contains(ev.relatedTarget as Node)) return;
    if (tipOpen()) tipSoon();
    else tipHide();
  });
  document.addEventListener('focusin', (ev) => {
    const target = ev.target as HTMLElement;
    // a control reached by keyboard says its truncated text too, as it does on hover
    const t = target.closest?.<HTMLElement>(TRUNC) ?? target.querySelector?.<HTMLElement>(TRUNC);
    if (t) markTruncated(t);
    const el = target.closest?.<HTMLElement>('[data-tip]') ?? null;
    if (el?.matches(':focus-visible')) tipLater(el);
    else tipHide();
  });
  // the focus left the control the tooltip is for (to nothing focusable, or out of the window)
  document.addEventListener('focusout', (ev) => {
    const cur = tipTarget();
    if (cur && cur.contains(ev.target as Node) && !cur.contains(ev.relatedTarget as Node)) tipHide();
  });
  window.addEventListener('blur', tipHide);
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
    const sc = el.closest('.sidebar__scroll') as (HTMLElement & { foldRuns?: number }) | null;
    if (!sc) return;
    sc.foldRuns = Math.max(0, (sc.foldRuns ?? 0) + by);
    sc.classList.toggle('is-folding', sc.foldRuns > 0);
  };
  document.addEventListener('transitionrun', (ev) => folding(ev, 1));
  document.addEventListener('transitionend', (ev) => folding(ev, -1));
  document.addEventListener('transitioncancel', (ev) => folding(ev, -1));
  window.addEventListener('resize', tipHide);
  // the live region's name follows the interface language
  const box = document.getElementById('announcer');
  if (box)
    $effect.root(() => {
      $effect(() => {
        void i18n.lang;
        box.setAttribute('aria-label', tr('通知'));
      });
    });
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
