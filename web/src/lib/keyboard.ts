// Reader shortcuts (docs/design.md §10.4). Disabled while typing, while a dialog is open and when
// the user turned shortcuts off (WCAG 2.1.4). Enter on a focused link or button keeps its meaning.

import { MOD } from './ui.svelte';

export type Action =
  | 'next'
  | 'prev'
  | 'select-next'
  | 'select-prev'
  | 'open'
  | 'open-original'
  | 'toggle-read'
  | 'toggle-star'
  | 'zen'
  | 'fulltext'
  | 'mark-all-read'
  | 'reload'
  | 'go-unread'
  | 'go-all'
  | 'go-starred'
  | 'help'
  | 'close';

/**
 * Help dialog groups: [group, [keys, description][]]. `keys` lists alternatives (j / k); within one, `+` joins keys
 * held together (Shift+A) and a space separates keys pressed one after the other (g u).
 */
export const HELP: [string, [string[], string][]][] = [
  [
    '阅读',
    [
      [['j', 'k'], '下一篇 / 上一篇并打开'],
      [['n', 'p'], '下一篇 / 上一篇（不打开）'],
      [['o', 'Enter'], '打开选中文章'],
      [['r'], '刷新列表'],
      [['f'], '专注阅读'],
      [['d'], '抓取全文 / 显示订阅原文'],
      [['v'], '在新标签页打开原文'],
      [['Esc'], '关闭文章 / 对话框'],
    ],
  ],
  [
    '标记',
    [
      [['m'], '切换已读'],
      [['s'], '切换星标'],
      [['Shift+A'], '当前范围全部标为已读'],
    ],
  ],
  [
    '转到',
    [
      [[`${MOD}+K`], '搜索或跳转'],
      [['g u'], '转到未读'],
      [['g a'], '转到全部'],
      [['g s'], '转到星标'],
      [['?'], '显示快捷键'],
    ],
  ],
];

const SINGLE: Record<string, Action> = {
  j: 'next',
  k: 'prev',
  n: 'select-next',
  p: 'select-prev',
  o: 'open',
  Enter: 'open',
  f: 'zen',
  d: 'fulltext',
  v: 'open-original',
  m: 'toggle-read',
  s: 'toggle-star',
  A: 'mark-all-read',
  r: 'reload',
  '?': 'help',
};

const AFTER_G: Record<string, Action> = { u: 'go-unread', a: 'go-all', s: 'go-starred' };

function typing(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  return !!el && (el.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(el.tagName));
}

/** Install the key handler; returns an uninstall function. */
export function shortcuts(enabled: () => boolean, run: (a: Action) => void): () => void {
  let pendingG = 0;
  const onKey = (e: KeyboardEvent): void => {
    // While an IME is composing, Enter and the arrows belong to the IME.
    if (e.isComposing || e.keyCode === 229 || e.defaultPrevented) return;
    if (e.ctrlKey || e.metaKey || e.altKey || typing(e.target)) return;
    if (document.querySelector('dialog[open]')) return;
    if (e.key === 'Escape') {
      run('close');
      return;
    }
    if (!enabled()) return;
    if (pendingG && Date.now() - pendingG < 1500) {
      pendingG = 0;
      const a = AFTER_G[e.key];
      if (a) {
        e.preventDefault();
        run(a);
      }
      return;
    }
    if (e.key === 'g') {
      pendingG = Date.now();
      return;
    }
    if (e.key === 'Enter' && (e.target as Element | null)?.closest?.('a, button')) return;
    const action = SINGLE[e.key];
    if (action) {
      e.preventDefault();
      run(action);
    }
  };
  window.addEventListener('keydown', onKey);
  return () => window.removeEventListener('keydown', onKey);
}
