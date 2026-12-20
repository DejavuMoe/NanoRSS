// The English catalog against the source, held by a test instead of by memory: every Chinese msgid the interface
// can show has an English entry, no entry is left that nothing shows, and an entry names the same placeholders as
// its msgid (a missing {n} would print nothing; an extra one would print "{n}").
import assert from 'node:assert/strict';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

type Message = string | { one?: string; other: string };

const SRC = fileURLToPath(new URL('..', import.meta.url));
const catalog = JSON.parse(readFileSync(new URL('../../public/i18n/en.json', import.meta.url), 'utf8')) as Record<string, Message>;

function sources(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) return sources(p);
    return /\.(ts|svelte)$/.test(name) && !name.endsWith('.test.ts') ? [p] : [];
  });
}

/** The code of a file without its comments (a comment may quote a msgid that is no longer shown). */
function code(text: string): string {
  let out = '';
  let i = 0;
  while (i < text.length) {
    const ch = text[i];
    if (ch === "'" || ch === '"') {
      const start = i++;
      while (i < text.length && text[i] !== ch && text[i] !== '\n') i += text[i] === '\\' ? 2 : 1;
      if (i < text.length && text[i] === ch) i++;
      out += text.slice(start, i);
    } else if (text.startsWith('/*', i)) {
      const end = text.indexOf('*/', i + 2);
      i = end < 0 ? text.length : end + 2;
    } else if (text.startsWith('<!--', i)) {
      const end = text.indexOf('-->', i + 4);
      i = end < 0 ? text.length : end + 3;
    } else if (text.startsWith('//', i)) {
      const end = text.indexOf('\n', i + 2);
      i = end < 0 ? text.length : end;
    } else {
      out += ch;
      i++;
    }
  }
  return out;
}

const files = sources(SRC).map((path) => ({ path: path.slice(SRC.length), text: code(readFileSync(path, 'utf8')) }));
assert.ok(files.length > 50, 'the source files were not found');

const QUOTED = String.raw`'((?:[^'\\\n]|\\.)*)'|"((?:[^"\\\n]|\\.)*)"`;
const unquote = (s: string): string => s.replace(/\\(.)/g, '$1');
const CJK = /[\u3000-\u303f\u3400-\u9fff\uff00-\uffef]/;

/** Chinese string literals that are not messages: text rules and the name of a language in that language. */
const NOT_MESSAGES = new Set(['日 $1', '一丨丶丿乀乁乙乚亅二十卜', '简体中文', '繁體中文', '日本語']);

/** Every Chinese string literal of the source: the msgids, the direct ones and those picked from a table. */
const literals = new Map<string, string>();
for (const f of files)
  for (const m of f.text.matchAll(new RegExp(QUOTED, 'g'))) {
    const s = unquote(m[1] ?? m[2] ?? '');
    if (CJK.test(s) && !NOT_MESSAGES.has(s)) literals.set(s, f.path);
  }

/** `trc('context', 'msgid')`: the catalog key is 'context|msgid'. */
const contextual = new Map<string, string>();
for (const f of files)
  for (const m of f.text.matchAll(new RegExp(String.raw`\btrc\(\s*(?:${QUOTED})\s*,\s*(?:${QUOTED})`, 'g')))
    contextual.set(`${unquote(m[1] ?? m[2] ?? '')}|${unquote(m[3] ?? m[4] ?? '')}`, f.path);

test('every Chinese msgid in the source has an English entry', () => {
  assert.ok(literals.size > 300, 'no msgids were found: the test reads nothing');
  const missing = [...literals].filter(([s]) => !(s in catalog)).map(([s, path]) => `${path}: ${s}`);
  assert.deepEqual(missing, []);
});

test('every tr() call names its msgid in the catalog', () => {
  const direct = files.flatMap((f) =>
    [...f.text.matchAll(new RegExp(String.raw`\btr\(\s*(?:${QUOTED})`, 'g'))].map((m) => ({ path: f.path, id: unquote(m[1] ?? m[2] ?? '') })),
  );
  assert.ok(direct.length > 300, 'no tr() calls were found: the test reads nothing');
  assert.deepEqual(
    direct.filter((d) => !(d.id in catalog)).map((d) => `${d.path}: ${d.id}`),
    [],
  );
});

test('every trc() call names its context and msgid in the catalog', () => {
  assert.ok(contextual.size > 0, 'no trc() calls were found');
  assert.deepEqual(
    [...contextual].filter(([key]) => !(key in catalog)).map(([key, path]) => `${path}: ${key}`),
    [],
  );
});

test('the catalog has no entry that nothing in the source shows', () => {
  const dead = Object.keys(catalog).filter((key) => (key.includes('|') ? !contextual.has(key) : !literals.has(key)));
  assert.deepEqual(dead, []);
});

const placeholders = (s: string): string[] => [...new Set([...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1] ?? ''))].sort();

test('an English entry names the same placeholders as its msgid', () => {
  const wrong: string[] = [];
  for (const [key, value] of Object.entries(catalog)) {
    const want = placeholders(key.includes('|') ? key.slice(key.indexOf('|') + 1) : key);
    const forms = typeof value === 'string' ? { text: value } : value;
    for (const [form, text] of Object.entries(forms)) {
      // a plural form may say "once" instead of "{n} times": it may leave {n} out, never add one
      const got = placeholders(text ?? '');
      const ok = form === 'one' ? got.every((p) => want.includes(p)) && want.filter((p) => p !== 'n').every((p) => got.includes(p)) : String(got) === String(want);
      if (!ok) wrong.push(`${key} [${form}]: ${got.join(',')} ≠ ${want.join(',')}`);
    }
  }
  assert.deepEqual(wrong, []);
});

test('a plural entry has the form for "other" and is chosen by {n}', () => {
  for (const [key, value] of Object.entries(catalog)) {
    if (typeof value === 'string') continue;
    assert.equal(typeof value.other, 'string', `${key} has no "other" form`);
    assert.ok(placeholders(key).includes('n'), `${key} is plural but its msgid has no {n}`);
  }
});
