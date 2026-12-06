import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { test } from 'node:test';

// A model is plain TypeScript: `node --test` runs it as it is. Stores (`*.svelte.ts`) wrap it in `$state`.

const dir = new URL('./', import.meta.url);

const BANNED: [RegExp, string][] = [
  [/(?<![\w$])\$(?:state|derived|effect|props|bindable|inspect|host)\b/, 'a Svelte rune'],
  [/['"][^'"\n]*\.svelte(?:\.[jt]s)?['"]/, 'an import of a .svelte or .svelte.ts file'],
  [/(?<![\w$.])(?:document|window|localStorage|sessionStorage)\b/, 'a browser global'],
];

export function withoutComments(src: string): string {
  return src.replace(/\/\*[\s\S]*?\*\//g, '').replace(/(^|[^:\\])\/\/.*$/gm, '$1');
}

/** What in a model's source breaks the rule, one entry per kind. */
export function impurities(src: string): string[] {
  const code = withoutComments(src);
  return BANNED.filter(([re]) => re.test(code)).map(([, what]) => what);
}

test('models stay plain TypeScript: no runes, no .svelte imports, no browser globals', () => {
  const files = readdirSync(dir).filter((f) => f.endsWith('.ts') && !f.endsWith('.test.ts'));
  assert.ok(files.length >= 10, `only ${files.length} model files found`);
  for (const file of files) {
    assert.deepEqual(impurities(readFileSync(new URL(file, dir), 'utf8')), [], `${file} is not pure`);
  }
});

test('the purity rule rejects what it is meant to reject', () => {
  assert.deepEqual(impurities('let n = $state(0);'), ['a Svelte rune']);
  assert.deepEqual(impurities('const d = $derived(a + b);'), ['a Svelte rune']);
  assert.deepEqual(impurities('$effect(() => {});'), ['a Svelte rune']);
  assert.deepEqual(impurities('let { a } = $props();'), ['a Svelte rune']);
  assert.deepEqual(impurities("import { data } from '../stores/data.svelte';"), ['an import of a .svelte or .svelte.ts file']);
  assert.deepEqual(impurities('import { t } from "../task.svelte.ts";'), ['an import of a .svelte or .svelte.ts file']);
  assert.deepEqual(impurities('document.title = x;'), ['a browser global']);
  assert.deepEqual(impurities('window.setTimeout(f, 1);'), ['a browser global']);
  assert.deepEqual(impurities('localStorage.getItem("k");'), ['a browser global']);
});

test('the purity rule accepts comments, strings of ours and ordinary code', () => {
  assert.deepEqual(impurities('// the store wraps it in $state\nconst a = 1;'), []);
  assert.deepEqual(impurities('/** `$state` object, read from the document */ const a = 1;'), []);
  assert.deepEqual(impurities("import { latest } from './async.ts';\nconst x = obj.window ?? 0;"), []);
  assert.deepEqual(impurities("const url = 'https://example.com/a';"), []);
});
