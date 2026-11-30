// Display helpers in the interface language, in the browser's time zone.

import { i18n, tr } from './i18n.svelte';

type Fmt = {
  rtf: Intl.RelativeTimeFormat;
  dtf: Intl.DateTimeFormat;
  tf: Intl.DateTimeFormat;
  df: Intl.DateTimeFormat;
};
const cache = new Map<string, Fmt>();
function f(): Fmt {
  const l = i18n.lang;
  let x = cache.get(l);
  if (!x) {
    x = {
      rtf: new Intl.RelativeTimeFormat(l, { numeric: 'auto' }),
      dtf: new Intl.DateTimeFormat(l, { dateStyle: 'medium', timeStyle: 'short' }),
      tf: new Intl.DateTimeFormat(l, { hour: '2-digit', minute: '2-digit', hour12: false }),
      df: new Intl.DateTimeFormat(l, { month: 'long', day: 'numeric', weekday: 'long' }),
    };
    cache.set(l, x);
  }
  return x;
}

const now = (): number => Date.now() / 1000;
const UNITS: [Intl.RelativeTimeFormatUnit, number][] = [
  ['minute', 60],
  ['hour', 3600],
  ['day', 86400],
  ['month', 2592000],
  ['year', 31536000],
];

/** "3 分钟前" / "in 2 days" for Unix seconds. */
export function relative(ts: number | null | undefined): string {
  if (ts == null) return '—';
  const diff = ts - now();
  const abs = Math.abs(diff);
  if (abs < 45) return tr('刚刚');
  let [unit, size] = UNITS[0]!;
  for (const [u, s] of UNITS) if (abs >= s) [unit, size] = [u, s];
  return f().rtf.format(Math.round(diff / size), unit);
}

export const dateTime = (ts: number | null | undefined): string => (ts == null ? '—' : f().dtf.format(ts * 1000));

const dayKey = (ts: number): string => new Date(ts * 1000).toDateString();

/** Day heading in the entry list: 今天 / 昨天 / a weekday date. */
export function dayLabel(ts: number): string {
  const k = dayKey(ts);
  if (k === dayKey(now())) return tr('今天');
  if (k === dayKey(now() - 86400)) return tr('昨天');
  return f().df.format(ts * 1000);
}

/** Clock time for the last two days, relative after that. */
export const listTime = (ts: number): string => (now() - ts < 172800 ? f().tf.format(ts * 1000) : relative(ts));

export const iso = (ts: number): string => new Date(ts * 1000).toISOString();

export const num = (n: number): string => i18n.nf.format(n);
export const badge = (n: number | undefined): string => (n ? (n > 999 ? '999+' : String(n)) : '');

export function hostname(url: string | null | undefined): string {
  try {
    return url ? new URL(url).hostname : '';
  } catch {
    return '';
  }
}

export function bytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1048576) return `${(n / 1024).toFixed(1)} KiB`;
  return `${(n / 1048576).toFixed(1)} MiB`;
}

export function duration(secs: number): string {
  if (secs % 86400 === 0) return tr('{n} 天', { n: secs / 86400 });
  if (secs % 3600 === 0) return tr('{n} 小时', { n: secs / 3600 });
  return tr('{n} 分钟', { n: Math.round(secs / 60) });
}
