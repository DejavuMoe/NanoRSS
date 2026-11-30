// Light / dark / system theme, remembered in localStorage (no inline script:
// CSP is `script-src 'self'`, so main.ts applies it before mounting).

export type Theme = 'system' | 'light' | 'dark';
const KEY = 'nanorss.theme';

function stored(): Theme {
  try {
    const t = localStorage.getItem(KEY);
    return t === 'light' || t === 'dark' ? t : 'system';
  } catch {
    return 'system';
  }
}

export const theme = $state({ current: stored() });

export function applyTheme(t: Theme = theme.current): void {
  theme.current = t;
  if (t === 'system') delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = t;
  try {
    if (t === 'system') localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, t);
  } catch {
    // storage blocked: the choice lasts for this page only
  }
}

export const NEXT_THEME: Record<Theme, Theme> = { system: 'light', light: 'dark', dark: 'system' };
export const THEME_ICON: Record<Theme, string> = { light: 'sun', dark: 'moon', system: 'monitor' };
export const THEME_NAME: Record<Theme, string> = { light: '浅色', dark: '深色', system: '跟随系统' };
