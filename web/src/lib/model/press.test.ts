import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createPressGate } from './press.ts';

/** A gate whose "after the click" is run by hand. */
function gate() {
  const queued: (() => void)[] = [];
  const g = createPressGate((work) => queued.push(work));
  return { ...g, afterClick: () => queued.splice(0).forEach((work) => work()), queued };
}

test('without a press, a field that is left is checked at once (Tab)', () => {
  const g = gate();
  const log: string[] = [];
  g.run(() => log.push('checked'));
  assert.deepEqual(log, ['checked']);
});

test('pressing Save right after emptying a field: nothing is drawn until the press is over and its click handled', () => {
  // the error used to appear on mouse-down, move the button 25px, and the click missed it
  const g = gate();
  const log: string[] = [];
  g.down();
  g.run(() => log.push('checked')); // the field loses the focus to the button
  // (lengths, not deepEqual with []: that would narrow `log` to an empty tuple for the lines below)
  assert.equal(log.length, 0);
  g.up();
  assert.equal(log.length, 0, 'not before the click that follows the release');
  log.push('click');
  g.afterClick();
  assert.deepEqual(log, ['click', 'checked']);
});

test('the check runs once, and the next field that is left without a press is checked at once again', () => {
  const g = gate();
  let n = 0;
  g.down();
  g.run(() => n++);
  g.up();
  g.up(); // a cancelled pointer and a window blur may both report the end
  g.afterClick();
  assert.equal(n, 1);
  g.run(() => n++);
  assert.equal(n, 2);
});

test('a press that leaves no field waits for nothing', () => {
  const g = gate();
  g.down();
  g.up();
  assert.equal(g.queued.length, 0);
});
