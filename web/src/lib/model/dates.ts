// Calendar days in the browser's time zone. Pure: no runes, no DOM (see ./purity.test.ts).

/** The calendar day of a Unix time, as a key two times can be compared by. */
export const dayKey = (ts: number): string => new Date(ts * 1000).toDateString();

/**
 * Whether `ts` falls today or yesterday, as of `now` (both Unix seconds). Yesterday is the calendar day before
 * today, not 24 hours ago: around a daylight saving change a day has 23 or 25 hours.
 */
export function dayOf(ts: number, now: number): 'today' | 'yesterday' | null {
  const k = dayKey(ts);
  const today = new Date(now * 1000);
  if (k === today.toDateString()) return 'today';
  if (k === new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1).toDateString()) return 'yesterday';
  return null;
}
