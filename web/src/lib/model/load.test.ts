import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createLoad } from './load.ts';
import { deferred } from './testing.ts';

/** A reader whose answers are given by hand, in any order. */
function reader<T>() {
  const asked: ReturnType<typeof deferred<T>>[] = [];
  const page = createLoad<T>(() => {
    const d = deferred<T>();
    asked.push(d);
    return d.promise;
  });
  return { page, answer: (i: number) => asked[i] ?? assert.fail(`nothing asked ${i}`) };
}

test('a page is loading until its first answer, then ready with the value', async () => {
  const { page, answer } = reader<string>();
  assert.deepEqual(page.state, { is: 'loading' });
  const done = page.load();
  assert.deepEqual(page.state, { is: 'loading' });
  answer(0).resolve('settings');
  await done;
  assert.deepEqual(page.state, { is: 'ready', value: 'settings' });
});

test('a page that cannot be read is failed, with the error as thrown: never an empty form', async () => {
  const { page, answer } = reader<string>();
  const done = page.load();
  const offline = new Error('offline');
  answer(0).reject(offline);
  await done;
  assert.deepEqual(page.state, { is: 'failed', error: offline });
});

test('retry: the failure stays on screen until the new answer arrives', async () => {
  const { page, answer } = reader<string>();
  const first = page.load();
  answer(0).reject(new Error('offline'));
  await first;
  const retry = page.load();
  assert.equal(page.state.is, 'failed');
  answer(1).resolve('settings');
  await retry;
  assert.deepEqual(page.state, { is: 'ready', value: 'settings' });
});

test('of two reads, the older answer never replaces the newer one', async () => {
  const { page, answer } = reader<string>();
  const first = page.load();
  const second = page.load();
  answer(1).resolve('new');
  await second;
  answer(0).resolve('old');
  await first;
  assert.deepEqual(page.state, { is: 'ready', value: 'new' });
  // nor does a late failure of the older read
  const third = page.load();
  const fourth = page.load();
  answer(3).resolve('newest');
  await fourth;
  answer(2).reject(new Error('late'));
  await third;
  assert.deepEqual(page.state, { is: 'ready', value: 'newest' });
});
