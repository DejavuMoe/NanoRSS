import assert from 'node:assert/strict';
import { test } from 'node:test';
import { latest, newest, single } from './async.ts';
import { deferred, tick } from './testing.ts';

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

test('newest: values handed over while one is being saved collapse into the last one', async () => {
  const sent: number[] = [];
  const first = deferred<void>();
  const second = deferred<void>();
  const save = newest<number>(
    async (v) => {
      sent.push(v);
      await (sent.length === 1 ? first : second).promise;
    },
    () => assert.fail('nothing failed'),
  );
  const done = save(1);
  void save(2);
  void save(3);
  assert.deepEqual(sent, [1]);
  first.resolve();
  await tick();
  assert.deepEqual(sent, [1, 3]);
  second.resolve();
  await done;
  assert.deepEqual(sent, [1, 3]);
});

test('newest: a save is the last one only while nothing newer is waiting', async () => {
  const seen: [number, boolean][] = [];
  const answer = deferred<void>();
  const save = newest<number>(
    async (v, last) => {
      await answer.promise;
      seen.push([v, last()]);
    },
    () => assert.fail('nothing failed'),
  );
  const done = save(1);
  void save(2);
  answer.resolve();
  await done;
  // the answer to 1 arrived when 2 was already wanted: only 2 may write over what is on screen
  assert.deepEqual(seen, [[1, false], [2, true]]);
});

test('newest: a failed save drops what was waiting, reports once, and the next value is saved again', async () => {
  const sent: number[] = [];
  const failures: unknown[] = [];
  const gate = deferred<void>();
  const save = newest<number>(
    async (v) => {
      sent.push(v);
      if (v === 1) await gate.promise;
    },
    (e) => failures.push(e),
  );
  const done = save(1);
  void save(2);
  gate.reject(new Error('offline'));
  await done;
  assert.deepEqual(sent, [1]);
  assert.equal(failures.length, 1);
  await save(3);
  assert.deepEqual(sent, [1, 3]);
});

test('newest: a value handed over while the failure is being handled is still saved', async () => {
  const sent: number[] = [];
  const reload = deferred<void>();
  const save = newest<number>(
    async (v) => {
      sent.push(v);
      if (v === 1) throw new Error('offline');
    },
    () => reload.promise,
  );
  const done = save(1);
  await tick();
  void save(2);
  reload.resolve();
  await done;
  assert.deepEqual(sent, [1, 2]);
});
