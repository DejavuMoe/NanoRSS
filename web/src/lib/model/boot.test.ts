import assert from 'node:assert/strict';
import { test } from 'node:test';
import { phase } from './boot.ts';

test('before the session is known the app is starting, or failed when it cannot be read', () => {
  assert.equal(phase('unknown', false, 'loading'), 'starting');
  assert.equal(phase('unknown', true, 'loading'), 'failed');
});

test('setup and sign-in come before anything about the shared data', () => {
  for (const shared of ['loading', 'ready'] as const) {
    assert.equal(phase('setup', false, shared), 'setup');
    assert.equal(phase('out', false, shared), 'signed-out');
  }
});

test('signed in: the app waits for the shared data, then opens', () => {
  assert.equal(phase('in', false, 'loading'), 'loading');
  assert.equal(phase('in', false, 'ready'), 'ready');
});

test('only the session read can fail the whole app: a failed shared read still opens it', () => {
  // the shared data answered (some of it with an error): the app is ready and each view says what it misses
  assert.equal(phase('in', false, 'ready'), 'ready');
  assert.equal(phase('in', true, 'ready'), 'ready');
});
