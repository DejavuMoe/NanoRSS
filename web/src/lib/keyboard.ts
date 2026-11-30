// Reader shortcuts (docs/design.md §10.4). Disabled while typing and when the
// user turned shortcuts off (WCAG 2.1.4).

export type Action =
  | 'next'
  | 'prev'
  | 'select-next'
  | 'select-prev'
  | 'open'
  | 'open-original'
  | 'toggle-read'
  | 'toggle-star'
  | 'mark-all-read'
  | 'reload'
  | 'go-unread'
  | 'go-all'
  | 'go-starred'
  | 'help'
  | 'close';

export const HELP: [string, string][] = [
  ['j / k', '下一篇 / 上一篇并打开'],
  ['n / p', '下一篇 / 上一篇（不打开）'],
  ['o / Enter', '打开选中文章'],
  ['v', '在新标签页打开原文'],
  ['m', '切换已读'],
  ['s', '切换星标'],
  ['Shift + A', '当前范围全部标为已读'],
  ['r', '刷新列表'],
  ['g u / g a / g s', '转到 未读 / 全部 / 星标'],
  ['?', '显示快捷键'],
  ['Esc', '关闭文章 / 对话框'],
];

const SINGLE: Record<string, Action> = {
  j: 'next',
  k: 'prev',
  n: 'select-next',
  p: 'select-prev',
  o: 'open',
  Enter: 'open',
  v: 'open-original',
  m: 'toggle-read',
  s: 'toggle-star',
  A: 'mark-all-read',
  r: 'reload',
  '?': 'help',
  Escape: 'close',
};

const AFTER_G: Record<string, Action> = { u: 'go-unread', a: 'go-all', s: 'go-starred' };

function typing(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  if (!el) return false;
  return el.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(el.tagName);
}

/** Install the key handler; returns an uninstall function. */
export function shortcuts(enabled: () => boolean, run: (a: Action) => void): () => void {
  let pendingG = 0;
  const onKey = (e: KeyboardEvent): void => {
    if (e.ctrlKey || e.metaKey || e.altKey || typing(e.target)) return;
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
    // Enter on a focused link or button keeps its native meaning.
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
