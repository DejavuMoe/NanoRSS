import assert from 'node:assert/strict';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { classesOf, KEEP, planClasses, projectClasses, renameClasses, words } from '../../scripts/compact-classes.ts';

const root = new URL('../../', import.meta.url);
const css = readFileSync(new URL('src/styles/app.css', root), 'utf8');

test('a class is renamed as a whole word, never inside a longer name or a custom property', () => {
  const plan = new Map([
    ['table__row', 'a'],
    ['table__row--feed', 'b'],
    ['is-on', 'c'],
  ]);
  assert.equal(renameClasses('<li class="table__row table__row--feed is-on">', plan), '<li class="a b c">');
  assert.equal(renameClasses('.table__row--feed .table__row { --is-on: 1; color: var(--is-on) }', plan), '.b .a { --is-on: 1; color: var(--is-on) }');
  assert.equal(renameClasses("'x-is-on' 'is-on-x' 'table__rows'", plan), "'x-is-on' 'is-on-x' 'table__rows'");
});

test('a plain word is renamed only where it is nothing but a class', () => {
  const plan = planClasses(
    '.chip { color: red } .input { color: red } dialog.dialog { color: red } .muted { color: red }',
    ['<span class="chip">a</span> <input class="input" /> <dialog class="dialog"></dialog> <p class="muted"></p> <!-- the muted text -->', 'el.addEventListener("input", f)'],
    [],
  );
  assert.ok(plan.has('chip'));
  assert.ok(plan.has('muted'), 'a comment that says the word does not use it');
  assert.ok(!plan.has('input'), 'also an element and an event');
  assert.ok(!plan.has('dialog'), 'also an element');
});

test('a class a view completes at run time stays whole, and so does one the specs name', () => {
  const plan = planClasses(
    '.notice--danger { x } .notice--warn { x } .tag--ok { x } .tag-big { x }',
    ['<div class="notice notice--{kind}"></div> <i class="tag tag--ok"></i> <b class="tag-big"></b>'],
    ['tag--ok'],
  );
  assert.deepEqual([...plan.keys()], ['tag-big']);
});

test('a new name is never one that a stylesheet or a view already has', () => {
  const plan = planClasses('.a { x } .b { x } .some-thing { x } .other-thing { x } .third-one { x }', ['<i class="some-thing other-thing third-one c d"></i>'], ['a', 'b']);
  assert.equal(plan.size, 3);
  for (const short of plan.values()) assert.ok(!['a', 'b', 'c', 'd'].includes(short), short);
});

test('the project: the plan is wide, short and without repeats', () => {
  const { plan } = projectClasses(root);
  assert.ok(plan.size > 150, `only ${plan.size} classes are renamed`);
  assert.equal(new Set(plan.values()).size, plan.size);
  for (const short of plan.values()) assert.match(short, /^[a-zA-Z]{1,2}$/);
  assert.deepEqual(projectClasses(root).plan, plan, 'the same sources give the same names');
});

test('the project: what a view completes at run time is not renamed', () => {
  const { plan } = projectClasses(root);
  for (const c of ['notice--danger', 'notice--warn', 'notice--ok', 'pager__link--next', 'table__why--error', 'table__why--paused'])
    assert.ok(classesOf(css).has(c) && !plan.has(c), c);
});

test('KEEP names classes that exist', () => {
  const known = classesOf(css);
  for (const c of KEEP) assert.ok(known.has(c), `${c} is not in app.css any more: take it out of KEEP`);
});

const e2e = fileURLToPath(new URL('../e2e/', root));
test('no class the browser tests name is renamed', { skip: !existsSync(e2e) && 'e2e/ is not part of this checkout' }, () => {
  const specs = (dir: string): string[] =>
    readdirSync(dir, { withFileTypes: true }).flatMap((e) =>
      e.name === 'node_modules' || e.name === 'playwright-report' ? [] : e.isDirectory() ? specs(`${dir}${e.name}/`) : e.name.endsWith('.ts') ? [`${dir}${e.name}`] : [],
    );
  const text = specs(e2e).map((f) => readFileSync(f, 'utf8')).join('\n');
  const named = [...projectClasses(root).plan.keys()].filter((c) => words([c], '').test(text));
  assert.deepEqual(named, [], `e2e/ names these classes: add them to KEEP in scripts/compact-classes.ts`);
});
