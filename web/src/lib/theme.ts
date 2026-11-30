// Light / dark / system theme, remembered in localStorage (no inline script:
// CSP is `script-src 'self'`, so main.ts applies it before mounting).

export type Theme = 'system' | 'light' | 'dark';
const KEY = 'nanorss.theme';

export function currentTheme(): Theme {
  const t = localStorage.getItem(KEY);
  return t === 'light' || t === 'dark' ? t : 'system';
}

export function applyTheme(t: Theme = currentTheme()): void {
  if (t === 'system') {
    delete document.documentElement.dataset.theme;
    localStorage.removeItem(KEY);
  } else {
    document.documentElement.dataset.theme = t;
    localStorage.setItem(KEY, t);
  }
}
