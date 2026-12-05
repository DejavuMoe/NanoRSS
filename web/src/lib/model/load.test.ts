import assert from 'node:assert/strict';
import { test } from 'node:test';
import { api, ApiError, setCsrfToken, setUnauthorizedHandler } from '../api/client.ts';
import { createLoad, createShared } from './load.ts';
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

test('a shared part that cannot be read fails the views that need it, not the others', async () => {
  const shared = createShared<'feeds' | 'proxies'>();
  const down = new Error('internal error');
  await shared.run('feeds', async () => {});
  await assert.rejects(shared.run('proxies', () => Promise.reject(down)));
  assert.equal(shared.failure(['feeds']), null);
  assert.equal(shared.failure(['feeds', 'proxies']), down);
});

test('a retry of a shared part that succeeds clears its failure', async () => {
  const shared = createShared<'proxies'>();
  await assert.rejects(shared.run('proxies', () => Promise.reject(new Error('x'))));
  await shared.run('proxies', async () => {});
  assert.equal(shared.failure(['proxies']), null);
});

test('a reload that fails after a good read keeps what is on screen instead of an error', async () => {
  const shared = createShared<'feeds'>();
  await shared.run('feeds', async () => {});
  await assert.rejects(shared.run('feeds', () => Promise.reject(new Error('offline'))));
  assert.equal(shared.failure(['feeds']), null);
});

test('old shared answers and failures cannot touch a new session', async () => {
  const shared = createShared<'feeds' | 'folders'>();
  const oldFeeds = deferred<string>();
  const oldFolders = deferred<string>();
  const newFeeds = deferred<string>();
  const values: string[] = [];
  const apply = (value: string) => values.push(value);
  const oldRead = shared.run('feeds', () => oldFeeds.promise, apply);
  const oldFailure = shared.run('folders', () => oldFolders.promise, apply);

  shared.reset();
  const newRead = shared.run('feeds', () => newFeeds.promise, apply);
  oldFeeds.resolve('old');
  oldFolders.reject(new Error('old failure'));
  await Promise.all([oldRead, oldFailure]);
  assert.deepEqual(values, []);
  assert.equal(shared.failure(['folders']), null);

  newFeeds.resolve('new');
  await newRead;
  assert.deepEqual(values, ['new']);
});

test('a delayed unauthorized response cannot sign out a newer session', async (t) => {
  const old = deferred<Response>();
  const current = deferred<Response>();
  t.mock.method(globalThis, 'fetch', (url: string) => (url.endsWith('/feeds') ? old.promise : current.promise));
  let signedOut = 0;
  setUnauthorizedHandler(() => signedOut++);

  setCsrfToken('first');
  const stale = assert.rejects(api('GET', '/feeds'), ApiError);
  setCsrfToken(null);
  setCsrfToken('second');
  old.resolve(new Response(null, { status: 401 }));
  await stale;
  assert.equal(signedOut, 0);

  const active = assert.rejects(api('GET', '/folders'), ApiError);
  current.resolve(new Response(null, { status: 401 }));
  await active;
  assert.equal(signedOut, 1);
});

test('after sign-out a shared part has to be read again', async () => {
  const shared = createShared<'feeds'>();
  await shared.run('feeds', async () => {});
  shared.reset();
  const down = new Error('down');
  await assert.rejects(shared.run('feeds', () => Promise.reject(down)));
  assert.equal(shared.failure(['feeds']), down);
});
