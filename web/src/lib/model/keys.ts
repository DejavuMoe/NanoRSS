// Which reader shortcut a key press is. The DOM checks (typing, an open dialog) are in ../keyboard.ts.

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
  | 'translate'
  | 'mark-all-read'
  | 'reload'
  | 'go-unread'
  | 'go-all'
  | 'go-starred'
  | 'help'
  | 'close';

const SINGLE: Record<string, Action> = {
  j: 'next',
  k: 'prev',
  n: 'select-next',
  p: 'select-prev',
  o: 'open',
  Enter: 'open',
  f: 'zen',
  d: 'fulltext',
  t: 'translate',
  v: 'open-original',
  m: 'toggle-read',
  s: 'toggle-star',
  r: 'reload',
  '?': 'help',
};

const AFTER_G: Record<string, Action> = { u: 'go-unread', a: 'go-all', s: 'go-starred' };

/** How long the second key of "g u" may wait. */
export const G_WAIT = 1500;

export type KeyPress = Pick<KeyboardEvent, 'key' | 'shiftKey'>;

/**
 * Reads key presses one after another. "g" waits for its second key; a key that does not complete it is read on
 * its own, so "g j" still moves to the next article. "A" is Shift+A (Caps Lock gives an "A" without Shift, which
 * must not mark everything read).
 */
export function createKeyReader(now: () => number) {
  /** when "g" was pressed, while it waits for its second key */
  let g: number | null = null;
  return {
    read(e: KeyPress): Action | null {
      const after = g != null && now() - g < G_WAIT ? AFTER_G[e.key] : undefined;
      g = null;
      if (after) return after;
      if (e.key === 'g' && !e.shiftKey) {
        // a second "g" starts the wait again
        g = now();
        return null;
      }
      if (e.key === 'A' || e.key === 'a') return e.shiftKey ? 'mark-all-read' : null;
      return SINGLE[e.key] ?? null;
    },
  };
}
