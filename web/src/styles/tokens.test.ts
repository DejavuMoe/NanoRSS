// The rules the two stylesheets are written by, held by a test instead of by memory (docs/ui/nanorss-review.md,
// round 12): tokens.css is the only place a raw colour, weight or layer is stated.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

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
