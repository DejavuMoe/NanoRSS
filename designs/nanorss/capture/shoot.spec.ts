// Renders every captured state from the prototype pages and saves it next to the product's screenshot.
import { mkdirSync, readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { test } from '@playwright/test';

const OUT = path.join(import.meta.dirname, 'out');
const PAGES: [string, string[]][] = [
  ['index.html', ['reader', 'dialog']],
  ['settings.html', ['settings']],
  ['auth.html', ['setup', 'login', 'boot']],
];
const SIZE = { desktop: { width: 1360, height: 820 }, phone: { width: 390, height: 844 } };

test('prototype states', async ({ page }) => {
  const states = readdirSync(path.join(OUT, 'states')).map((f) => JSON.parse(readFileSync(path.join(OUT, 'states', f), 'utf8')));
  for (const s of states) {
    const file = s.name.startsWith('public-') ? `${s.name.replace(/-phone$/, '')}.html` : PAGES.find(([, p]) => p.some((x) => s.name.startsWith(`${x}-`)))?.[0];
    if (!file) continue;
    await page.setViewportSize(SIZE[s.viewport as 'desktop' | 'phone']);
    for (const theme of ['light', 'dark']) {
      await page.goto(`/${file}?state=${s.name}&theme=${theme}`);
      await page.evaluate(() => document.fonts.ready);
      await page.waitForTimeout(250);
      if (s.name.startsWith('public-')) await page.evaluate((t) => (document.documentElement.dataset.theme = t), theme);
      const dir = path.join(OUT, 'proto', `${s.viewport}-${theme}`);
      mkdirSync(dir, { recursive: true });
      await page.screenshot({ path: path.join(dir, `${s.name}.png`), animations: 'disabled', caret: 'hide' });
    }
  }
});
