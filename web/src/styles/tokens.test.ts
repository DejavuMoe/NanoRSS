// The rules the stylesheets are written by, held by a test instead of by memory (docs/ui/foundations.md, tokens):
// tokens.css is the only place a raw colour, weight or layer is stated; the public page's stylesheet copies its
// colours; every icon the page ships is drawn somewhere.
import assert from 'node:assert/strict';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const read = (name: string): string => readFileSync(new URL(name, import.meta.url), 'utf8').replace(/\/\*[\s\S]*?\*\//g, '');
const tokens = read('./tokens.css');
const app = read('./app.css');

/** The declarations of the first rule whose selector is `selector`, in order. */
function declarations(css: string, selector: string): string[] {
  const at = css.indexOf(selector);
  assert.notEqual(at, -1, `no rule for ${selector}`);
  const open = css.indexOf('{', at);
  return css
    .slice(open + 1, css.indexOf('}', open))
    .split(';')
    .map((d) => d.trim().replace(/\s+/g, ' '))
    .filter(Boolean);
}

/** Every value given to `property` in app.css. */
const values = (property: string): string[] =>
  [...app.matchAll(new RegExp(`(?<![\\w-])${property}\\s*:\\s*([^;}]+)`, 'g'))].map((m) => (m[1] ?? '').trim());

test('the dark palette is written twice (the system setting, the explicit choice) and both say the same', () => {
  // light-dark() would say it once, and raise the oldest supported Safari to 17.5
  const system = declarations(tokens, ":root:not([data-theme='light'])");
  const chosen = declarations(tokens, ":root[data-theme='dark']");
  assert.ok(system.length >= 10, 'the dark palette was not found');
  assert.deepEqual(system, chosen);
});

test('every dark token overrides a token the light palette defines', () => {
  const light = new Set(declarations(tokens, ':root').map((d) => d.split(':')[0]));
  for (const d of declarations(tokens, ":root[data-theme='dark']")) {
    const name = d.split(':')[0] ?? '';
    assert.ok(name === 'color-scheme' || light.has(name), `${name} is only defined for the dark theme`);
  }
});

test('app.css states no raw colour', () => {
  assert.deepEqual(app.match(/#[0-9a-f]{3,8}\b(?![\w-])|\b(?:rgb|hsl|hwb|lab|lch|oklab|oklch)a?\(/gi) ?? [], []);
  assert.deepEqual(app.match(/:\s*(?:white|black)\b/gi) ?? [], []);
});

test('app.css takes every font weight from a token', () => {
  assert.ok(values('font-weight').length > 20, 'no font weights were found: the test reads nothing');
  for (const v of values('font-weight')) assert.match(v, /^var\(--fw-[a-z]+\)$/, `font-weight: ${v}`);
  for (const v of values('font')) assert.ok(v === 'inherit' || v.startsWith('var(--fw-'), `font: ${v}`);
});

test('app.css takes every layer from a token', () => {
  assert.ok(values('z-index').length > 5, 'no layers were found: the test reads nothing');
  for (const v of values('z-index')) assert.match(v, /^(?:var\(--z-[a-z]+\)|calc\(var\(--z-[a-z]+\) \+ \d\))$/, `z-index: ${v}`);
});

test('app.css uses no token that tokens.css does not define', () => {
  const defined = new Set([...tokens.matchAll(/(--[\w-]+)\s*:/g)].map((m) => m[1]));
  // set and read inside app.css itself (a component's own knob), not a design token
  const local = new Set([...app.matchAll(/(--[\w-]+)\s*:/g)].map((m) => m[1]));
  const missing = [...new Set([...app.matchAll(/var\((--[\w-]+)/g)].map((m) => m[1] ?? ''))].filter((t) => !defined.has(t) && !local.has(t));
  assert.deepEqual(missing, []);
});

/** The custom properties a rule sets, as name → value (whitespace collapsed). */
function properties(decls: string[]): Map<string, string> {
  const out = new Map<string, string>();
  for (const d of decls) {
    const i = d.indexOf(':');
    if (d.startsWith('--') && i > 0) out.set(d.slice(0, i).trim(), d.slice(i + 1).trim().toLowerCase());
  }
  return out;
}

test('the public page states the same colours as the app, light and dark', () => {
  // src/public/style.css is served by the backend without the app's build: it holds copies of the tokens it uses
  const pub = readFileSync(new URL('../../../src/public/style.css', import.meta.url), 'utf8').replace(/\/\*[\s\S]*?\*\//g, '');
  const light = properties(declarations(tokens, ':root'));
  const dark = properties(declarations(tokens, ":root[data-theme='dark']"));
  const pubLight = properties(declarations(pub, ':root'));
  const media = pub.indexOf('@media (prefers-color-scheme: dark)');
  assert.notEqual(media, -1, 'the public page has no dark palette');
  const pubDark = properties(declarations(pub.slice(media), ':root'));
  const colour = /^#[0-9a-f]{3,8}$/;
  let compared = 0;
  for (const [name, value] of pubLight) {
    if (!colour.test(value)) continue;
    compared++;
    assert.equal(value, light.get(name), `${name} (light) differs from tokens.css`);
  }
  for (const [name, value] of pubDark) {
    if (!colour.test(value)) continue;
    compared++;
    assert.equal(value, dark.get(name) ?? light.get(name), `${name} (dark) differs from tokens.css`);
  }
  assert.ok(compared >= 15, 'no colours were compared: the test reads nothing');
});

test('every icon in the page\'s sprite is drawn somewhere in the app', () => {
  const html = readFileSync(new URL('../../index.html', import.meta.url), 'utf8');
  const ids = [...html.matchAll(/<symbol id="i-([\w-]+)"/g)].map((m) => m[1] ?? '');
  assert.ok(ids.length > 20, 'no icons were found: the test reads nothing');
  const files = (dir: string): string[] =>
    readdirSync(dir).flatMap((n) => {
      const p = join(dir, n);
      return statSync(p).isDirectory() ? files(p) : /\.(svelte|ts)$/.test(n) && !n.endsWith('.test.ts') ? [p] : [];
    });
  // An icon is named as a string: id="name", icon="name", an expression (icon={on ? 'a' : 'b'}) or a table of names
  // (THEME_ICON, the settings sections). The pure models draw nothing, and no other attribute names an icon
  // (class="link" is not the icon "link"); comments do not count.
  const src = files(fileURLToPath(new URL('..', import.meta.url)))
    .filter((p) => !/[\\/]lib[\\/]model[\\/]/.test(p))
    .map((p) =>
      readFileSync(p, 'utf8')
        .replace(/\/\*[\s\S]*?\*\/|<!--[\s\S]*?-->|(^|[^:'"\\])\/\/.*$/gm, '$1')
        .replace(/(?<![\w-])(?!(?:id|icon)=)[\w:-]+="[^"]*"/g, ''),
    )
    .join('\n');
  const unused = ids.filter((id) => !new RegExp(`['"\`]${id}['"\`]`).test(src));
  assert.deepEqual(unused, []);
});
