import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createArm } from './arm.ts';

function harness() {
  let clock = 1000;
  const arm = createArm(() => clock, 400);
  return { arm, later: (ms: number) => (clock += ms) };
}

test('arming, then confirming past the guard runs the action once', () => {
  const { arm, later } = harness();
  arm.set('unsub1');
  assert.equal(arm.is('unsub1'), true);
  // the press that armed it cannot also confirm it
  assert.equal(arm.ready(), false);
  assert.equal(arm.start('unsub1'), false);
  later(400);
  assert.equal(arm.start('unsub1'), true);
  assert.equal(arm.running('unsub1'), true);
  // a second press while it runs starts nothing
  assert.equal(arm.start('unsub1'), false);
  arm.finish('unsub1');
  assert.deepEqual(arm.state, { is: 'idle' });
});

test('Esc, Cancel or a press elsewhere disarms, but never while the action runs', () => {
  const { arm, later } = harness();
  arm.set('proxy3');
  arm.clear();
  assert.equal(arm.is('proxy3'), false);
  arm.set('proxy3');
  later(500);
  assert.equal(arm.start('proxy3'), true);
  arm.clear();
  // its busy state stays on screen until it is over
  assert.equal(arm.is('proxy3'), true);
  assert.equal(arm.running(), true);
  arm.finish('proxy3');
  assert.equal(arm.is('proxy3'), false);
});

test('one control is armed at a time; a running one keeps its place', () => {
  const { arm, later } = harness();
  arm.set('a');
  arm.set('b');
  assert.equal(arm.is('a'), false);
  assert.equal(arm.is('b'), true);
  later(500);
  arm.start('b');
  arm.set('c');
  assert.equal(arm.is('b'), true);
  assert.equal(arm.is('c'), false);
  // finishing another key changes nothing
  arm.finish('c');
  assert.equal(arm.running('b'), true);
});

test('signing out resets a running control too', () => {
  const { arm, later } = harness();
  arm.set('bulk');
  later(500);
  arm.start('bulk');
  arm.reset();
  assert.deepEqual(arm.state, { is: 'idle' });
  // the action that was running ends later and changes nothing
  arm.set('other');
  arm.finish('bulk');
  assert.equal(arm.is('other'), true);
});
