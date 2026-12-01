import assert from 'node:assert/strict';
import { test } from 'node:test';
import { phase } from './boot.ts';

test('before the session is known the app is starting, or failed when it cannot be read', () => {
  assert.equal(phase('unknown', false, 'loading'), 'starting');
  assert.equal(phase('unknown', true, 'loading'), 'failed');
});

test('setup and sign-in come before anything about the shared data', () => {
  for (const shared of ['loading', 'ready', 'failed'] as const) {
    assert.equal(phase('setup', false, shared), 'setup');
    assert.equal(phase('out', false, shared), 'signed-out');
  }
});

test('a session that ended while its data was loading shows sign-in, not the error', () => {
  assert.equal(phase('out', false, 'failed'), 'signed-out');
});

test('signed in: the shared data decides', () => {
  assert.equal(phase('in', false, 'loading'), 'loading');
  assert.equal(phase('in', false, 'failed'), 'failed');
  assert.equal(phase('in', false, 'ready'), 'ready');
});
