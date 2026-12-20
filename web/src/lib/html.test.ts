import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

// The SPA renders HTML only from fields the server sanitised (ammonia): before storing them, or, for a translation,
// after the service answered and before keeping it. A new `{@html}` needs a
// new entry here, and so a reviewer's eyes.
const SANITISED = new Set(['detail.full_html', 'detail.content_html', 'translation.html']);

const src = new URL('../', import.meta.url);

/** The `{@html …}` expressions of a Svelte file that are not on the allowlist. */
export function unsafeHtml(svelte: string): string[] {
  return [...svelte.matchAll(/\{@html\s+([^}]*)\}/g)].map((m) => m[1]!.trim()).filter((expr) => !SANITISED.has(expr));
}

function svelteFiles(dir: URL): URL[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) =>
    e.isDirectory() ? svelteFiles(new URL(`${e.name}/`, dir)) : e.name.endsWith('.svelte') ? [new URL(e.name, dir)] : [],
  );
}

test('{@html} renders only server-sanitised fields', () => {
  const files = svelteFiles(src);
  assert.ok(files.length > 20, `only ${files.length} components found`);
  let seen = 0;
  for (const file of files) {
    const text = readFileSync(file, 'utf8');
    seen += [...text.matchAll(/\{@html\s/g)].length;
    assert.deepEqual(unsafeHtml(text), [], `${fileURLToPath(file)} renders an expression that is not allowlisted`);
  }
  assert.ok(seen >= 1, 'no {@html} found at all: is the scan still looking at the right files?');
});

test('the {@html} rule rejects anything that is not an allowlisted field', () => {
  assert.deepEqual(unsafeHtml('{@html rawInput}'), ['rawInput']);
  assert.deepEqual(unsafeHtml('{@html entry.summary_text}'), ['entry.summary_text']);
  assert.deepEqual(unsafeHtml('{@html detail.full_html + extra}'), ['detail.full_html + extra']);
  assert.deepEqual(unsafeHtml('{@html  tr(message) }'), ['tr(message)']);
  assert.deepEqual(unsafeHtml('{@html detail.full_html}{@html userHtml}'), ['userHtml']);
});

test('the {@html} rule accepts the sanitised fields', () => {
  assert.deepEqual(unsafeHtml('{@html detail.full_html}'), []);
  assert.deepEqual(unsafeHtml('{@html detail.content_html}'), []);
  assert.deepEqual(unsafeHtml('<p>{text}</p>'), []);
});
