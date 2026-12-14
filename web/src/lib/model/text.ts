// Text rules of the interface, pure so they run under `node --test`. lib/format.ts applies them to what Intl
// writes; the views use the rest directly.

const HAN = '\\u3400-\\u4dbf\\u4e00-\\u9fff\\uf900-\\ufaff';
const GAP = new RegExp(`([${HAN}])(?=[A-Za-z0-9])|([A-Za-z0-9])(?=[${HAN}])|(日)(?=星期|周)`, 'g');

/**
 * A half-width space between Chinese and Latin letters or digits, the rule every string of the interface follows
 * («4 天前», «12 月 2 日 星期三»). Intl writes Chinese dates without it, so its output goes through here. The weekday
 * after a date is a word of its own and gets a space too. One pass: each match is the character before a gap.
 */
export const spaced = (s: string): string => s.replace(GAP, '$1$2$3 ');

const compact = new Map<string, { nf: Intl.NumberFormat; text: Map<number, string> }>();

/**
 * A count in one form wherever it is shown (a list header, a sidebar badge): exact below 1000, then short («1.2 万»,
 * «1.2K»). A formatter is built once per language, and the words once per count (the badges repeat on every redraw;
 * the memo is dropped when it holds 2048).
 */
export function compactCount(n: number, lang: string): string {
  if (n < 1000) return String(n);
  let c = compact.get(lang);
  if (!c) compact.set(lang, (c = { nf: new Intl.NumberFormat(lang, { notation: 'compact', maximumFractionDigits: 1 }), text: new Map() }));
  let s = c.text.get(n);
  if (s === undefined) {
    if (c.text.size >= 2048) c.text.clear();
    c.text.set(n, (s = spaced(c.nf.format(n))));
  }
  return s;
}

/** The file name at the end of a URL's path, decoded; empty when the path names no file. */
export function fileName(url: string): string {
  let path: string;
  try {
    path = new URL(url).pathname;
  } catch {
    return '';
  }
  const last = path.split('/').filter(Boolean).pop() ?? '';
  try {
    return decodeURIComponent(last);
  } catch {
    return last;
  }
}

/** East Asian wide characters: Hangul jamo, CJK and its punctuation, kana, Hangul, full-width forms. */
const WIDE = new RegExp('[\\u1100-\\u115f\\u2e80-\\ua4cf\\uac00-\\ud7a3\\uf900-\\ufaff\\ufe30-\\ufe4f\\uff00-\\uff60]');

/** Length of a title in Latin-letter widths: a Chinese character is about two. */
export function titleWidth(s: string): number {
  let n = 0;
  for (const c of s) n += c >= '\u1100' && WIDE.test(c) ? 2 : 1;
  return n;
}

/**
 * A title long enough that the article's heading steps one size down (about four lines at the larger size). The
 * public page draws the same headings and counts the same way (`LONG_TITLE` in src/public/mod.rs).
 */
const LONG_TITLE = 120;
export const isLongTitle = (s: string | null | undefined): boolean => titleWidth(s ?? '') >= LONG_TITLE;

const norm = (s: string): string => s.replace(/\s+/g, ' ').trim().toLowerCase();

/**
 * The summary says nothing the title does not. A feed without titles gets the first 80 characters of the text as
 * its title (src/feed/mod.rs), so the summary then starts with the whole title; or the summary simply repeats it.
 * The list shows the title alone.
 */
export function repeatsTitle(title: string | null | undefined, summary: string | null | undefined): boolean {
  const t = norm(title ?? '').replace(/(?:…|\.\.\.)$/, '');
  const s = norm(summary ?? '');
  if (!t || !s.startsWith(t)) return false;
  return [...t].length >= Math.min([...s].length, MADE_TITLE) - 2;
}
/** Characters of the text a title is made from when the entry has none. */
const MADE_TITLE = 80;

/**
 * A key spec as drawn (ui/Keys.svelte): steps pressed one after another (separated by a space: "g u"), each a set of
 * keys held together (joined by "+": "Shift+A"). A lone "+" is the plus key.
 */
export function keySteps(spec: string): string[][] {
  return spec.split(' ').map((step) => (step === '+' ? ['+'] : step.split('+')));
}

/**
 * The letter of a feed's monogram: the first letter or digit of its title, skipping characters of one or two
 * strokes that would read as a sign in a small box (一 as a minus, 丨 as a bar, 十 as a plus).
 */
const SIGNLIKE = new Set([...'一丨丶丿乀乁乙乚亅二十卜']);
export function monogram(title: string | null | undefined): string {
  for (const c of (title ?? '').match(/[\p{L}\p{N}]/gu) ?? []) if (!SIGNLIKE.has(c)) return c.toUpperCase();
  return '#';
}
