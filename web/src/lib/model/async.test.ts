import assert from 'node:assert/strict';
import { test } from 'node:test';
import { latest, newest, optimistic, single } from './async.ts';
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

/** A screen value and a server that answers when told to. */
function board(start: string) {
  let screen = start;
  const calls: { value: string; answer: ReturnType<typeof deferred<string>> }[] = [];
  const failures: unknown[] = [];
  const change = optimistic<string>({
    read: () => screen,
    write: (v) => (screen = v),
    save: (value) => {
      const answer = deferred<string>();
      calls.push({ value, answer });
      return answer.promise;
    },
    failed: (e) => failures.push(e),
  });
  return { change, calls, failures, screen: () => screen, call: (i: number) => calls[i] ?? assert.fail(`no call ${i}`) };
}

test('optimistic: a change is on screen before the server answers, and its answer is what stays', async () => {
  const b = board('abc');
  const done = b.change('bac');
  assert.equal(b.screen(), 'bac');
  b.call(0).answer.resolve('bac!');
  await done;
  assert.equal(b.screen(), 'bac!');
});

test('optimistic: quick changes are one more request, and the answer to the older one never shows', async () => {
  const b = board('abc');
  const done = b.change('bac');
  void b.change('bca');
  void b.change('cba');
  assert.deepEqual(b.calls.map((c) => c.value), ['bac']);
  b.call(0).answer.resolve('bac');
  await tick();
  // the list did not jump back to the first answer while the newest order was still unsaved
  assert.equal(b.screen(), 'cba');
  assert.deepEqual(b.calls.map((c) => c.value), ['bac', 'cba']);
  b.call(1).answer.resolve('cba');
  await done;
  assert.equal(b.screen(), 'cba');
});

test('optimistic: a change that cannot be saved is taken back, and said once', async () => {
  const b = board('abc');
  const done = b.change('bac');
  void b.change('bca');
  b.call(0).answer.reject(new Error('offline'));
  await done;
  assert.equal(b.screen(), 'abc');
  assert.equal(b.failures.length, 1);
  assert.equal(b.calls.length, 1);
});

test('optimistic: after a failure the screen goes back to the last order the server confirmed, not the first', async () => {
  const b = board('abc');
  const done = b.change('bac');
  void b.change('bca');
  b.call(0).answer.resolve('bac');
  await tick();
  b.call(1).answer.reject(new Error('offline'));
  await done;
  assert.equal(b.screen(), 'bac');
  // and the next change starts from there
  const again = b.change('cab');
  b.call(2).answer.resolve('cab');
  await again;
  assert.equal(b.screen(), 'cab');
});
