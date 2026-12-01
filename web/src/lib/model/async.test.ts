import assert from 'node:assert/strict';
import { test } from 'node:test';
import { latest, single } from './async.ts';
import { deferred } from './testing.ts';

test('single: a call made while the action runs joins that run', async () => {
  let runs = 0;
  const gate = deferred<number>();
  const act = single(() => {
    runs++;
    return gate.promise;
  });
  const a = act();
  const b = act();
  gate.resolve(7);
  assert.deepEqual(await Promise.all([a, b]), [7, 7]);
  assert.equal(runs, 1);
});

test('single: the action can run again once it has finished, also after a failure', async () => {
  let runs = 0;
  const act = single(async (fail: boolean) => {
    runs++;
    if (fail) throw new Error('no');
  });
  await assert.rejects(act(true));
  await act(false);
  assert.equal(runs, 2);
});

test('latest: only the newest request is current', () => {
  const seq = latest();
  const first = seq.begin();
  assert.equal(first(), true);
  const second = seq.begin();
  assert.equal(first(), false);
  assert.equal(second(), true);
});

test('latest: cancel makes every pending request stale', () => {
  const seq = latest();
  const pending = seq.begin();
  seq.cancel();
  assert.equal(pending(), false);
  assert.equal(seq.begin()(), true);
});
