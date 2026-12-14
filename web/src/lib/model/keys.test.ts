import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createKeyReader, G_WAIT } from './keys.ts';

function reader() {
  let clock = 0;
  const keys = createKeyReader(() => clock);
  const press = (key: string, shiftKey = false) => keys.read({ key, shiftKey });
  return { press, later: (ms: number) => (clock += ms) };
}

test('single keys are read on their own', () => {
  const { press } = reader();
  assert.equal(press('j'), 'next');
  assert.equal(press('?', true), 'help');
  assert.equal(press('x'), null);
});

test('g then u, a or s goes to a view', () => {
  const { press } = reader();
  assert.equal(press('g'), null);
  assert.equal(press('u'), 'go-unread');
  // the wait is over: "u" alone is nothing
  assert.equal(press('u'), null);
  press('g');
  assert.equal(press('s'), 'go-starred');
});

test('a key that does not complete "g" is read on its own, not swallowed', () => {
  const { press } = reader();
  press('g');
  assert.equal(press('j'), 'next');
  press('g');
  assert.equal(press('m'), 'toggle-read');
  // "g g u": the second g waits again
  press('g');
  assert.equal(press('g'), null);
  assert.equal(press('u'), 'go-unread');
});

test('"g" waits only so long', () => {
  const { press, later } = reader();
  press('g');
  later(G_WAIT);
  // too late for "g s": it is "s" alone
  assert.equal(press('s'), 'toggle-star');
});

test('mark all read is Shift+A, never an "A" from Caps Lock', () => {
  const { press } = reader();
  assert.equal(press('A', true), 'mark-all-read');
  assert.equal(press('A', false), null);
  assert.equal(press('a', false), null);
  // after "g", Shift+A is not "g a"
  press('g');
  assert.equal(press('A', true), 'mark-all-read');
});
