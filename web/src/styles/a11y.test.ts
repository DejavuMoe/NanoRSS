import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

// A control that is working says so with `aria-busy`, which assistive technology reads and the stylesheet draws.
// There is no second, visual-only `busy` class to fall out of step with it.

const css = readFileSync(new URL('./app.css', import.meta.url), 'utf8');

const withoutComments = (s: string): string => s.replace(/\/\*[\s\S]*?\*\//g, '');

/** Does the stylesheet draw `[aria-busy="true"]`? */
export function stylesAriaBusy(sheet: string): boolean {
  return /\[aria-busy=["']?true["']?\][^{}]*\{/.test(withoutComments(sheet));
}

/** Class selectors that spell the busy state as a class (`.busy`, `.is-busy`, `.btn--busy`). */
export function busyClasses(sheet: string): string[] {
  return withoutComments(sheet).match(/\.[\w-]*busy(?![\w-])/g) ?? [];
}

test('app.css draws the busy state from aria-busy', () => {
  assert.ok(stylesAriaBusy(css), 'no rule for [aria-busy="true"]');
});

test('app.css has no busy class', () => {
  assert.deepEqual(busyClasses(css), []);
});

test('the busy rules reject a class and a missing attribute rule', () => {
  assert.ok(!stylesAriaBusy('.btn { color: red } .busy { opacity: .5 }'));
  assert.ok(stylesAriaBusy('.btn[aria-busy="true"] { color: red }'));
  assert.ok(stylesAriaBusy(':is(.btn, .iconbtn)[aria-busy="true"]::after { color: red }'));
  assert.ok(!stylesAriaBusy('/* [aria-busy="true"] { } */ .a { }'), 'a comment does not style anything');
  assert.deepEqual(busyClasses('.btn.busy { x: y }'), ['.busy']);
  assert.deepEqual(busyClasses('.is-busy::after, .btn--busy { x: y }'), ['.is-busy', '.btn--busy']);
  assert.deepEqual(busyClasses('/* no .busy class */ .btn[aria-busy="true"] { x: y }'), []);
});
