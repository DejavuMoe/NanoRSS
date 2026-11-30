// Small display helpers (Chinese UI).

const rtf = new Intl.RelativeTimeFormat('zh-CN', { numeric: 'auto' });
const dtf = new Intl.DateTimeFormat('zh-CN', { dateStyle: 'medium', timeStyle: 'short' });

/** "3 分钟前" / "2 天后" for Unix seconds. */
export function relative(ts: number | null | undefined, now = Date.now() / 1000): string {
  if (ts == null) return '—';
  const diff = ts - now;
  const abs = Math.abs(diff);
  if (abs < 45) return '刚刚';
  const units: [Intl.RelativeTimeFormatUnit, number][] = [
    ['minute', 60],
    ['hour', 3600],
    ['day', 86400],
    ['month', 2592000],
    ['year', 31536000],
  ];
  let unit: Intl.RelativeTimeFormatUnit = 'minute';
  let size = 60;
  for (const [u, s] of units) {
    if (abs >= s) [unit, size] = [u, s];
  }
  return rtf.format(Math.round(diff / size), unit);
}

export function dateTime(ts: number | null | undefined): string {
  return ts == null ? '—' : dtf.format(new Date(ts * 1000));
}

export function hostname(url: string | null | undefined): string {
  if (!url) return '';
  try {
    return new URL(url).hostname;
  } catch {
    return '';
  }
}

export function bytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KiB`;
  return `${(n / 1024 / 1024).toFixed(1)} MiB`;
}

export function duration(secs: number): string {
  if (secs % 86400 === 0) return `${secs / 86400} 天`;
  if (secs % 3600 === 0) return `${secs / 3600} 小时`;
  return `${Math.round(secs / 60)} 分钟`;
}
