// Keeps what is being read where it is while the original is replaced by its translation, whole or a part of it: both
// have the same blocks in the same order, so the one at the top of the window stays there. Done here, not by the
// browser's scroll anchoring: Safari has none, and it cannot follow an element that is replaced. It is off meanwhile,
// so that the two do not add up.
import { tick } from 'svelte';

/** Never cut in two by the server, so there are as many before as after. */
const BLOCKS = '.prose :is(p, h1, h2, h3, h4, h5, h6, pre, tr, img)';

/** Call before the page changes; resolves once the scroller is where it belongs. */
export async function hold(scroller: HTMLElement): Promise<void> {
  const all = (s: string): Element[] => Array.from(scroller.querySelectorAll(s));
  // text without any block to go by: the parts themselves
  const by = all(BLOCKS).length ? BLOCKS : '.part';
  const top = (e: Element | undefined): number | undefined => e?.getBoundingClientRect().top;
  const edge = top(scroller)!;
  const at = all(by).findIndex((e) => e.getBoundingClientRect().bottom > edge);
  const before = top(all(by)[at]);
  // at the head of the article there is nothing to hold
  if (before == null || (at === 0 && before >= edge)) return;
  scroller.style.overflowAnchor = 'none';
  await tick();
  const after = top(all(by)[at]);
  if (after != null && after !== before) scroller.scrollTop += after - before;
  requestAnimationFrame(() => (scroller.style.overflowAnchor = ''));
}
