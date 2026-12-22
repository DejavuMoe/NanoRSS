import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { EntryDetail, EntryPage, EntrySummary } from '../api/types';
import { activeEntryId, createEntries, refreshKey, type EntriesIO } from './entries.ts';
import { deferred, tick } from './testing.ts';

const entry = (id: number, over: Partial<EntryDetail> = {}): EntryDetail => ({
  id,
  feed_id: 1,
  title: `entry ${id}`,
  url: `https://feed.example/${id}`,
  author: null,
  summary_text: null,
  published_at: null,
  sort_at: 1000 - id,
  read: false,
  starred: false,
  enclosures: null,
  updated_at: null,
  feed_title: 'Feed',
  content_html: '<p>text</p>',
  full_html: null,
  ...over,
});
const page = (ids: number[], next: string | null = null): EntryPage => ({ items: ids.map((id) => entry(id) as EntrySummary), next_cursor: next, newest_cursor: 'newest' });

const ioByHarness = new WeakMap<object, EntriesIO>();
const ioOf = (h: { entries: object }): EntriesIO => ioByHarness.get(h.entries) ?? assert.fail('no io');

/** An API whose answers are given by hand, in any order. */
function harness(markReadOnOpen = false) {
  const calls: { method: string; path: string; body?: unknown; resolve: (v: unknown) => void; reject: (e: unknown) => void }[] = [];
  const counters = { unread: 10, starred: 0, recounts: 0 };
  const slept: number[] = [];
  const io: EntriesIO = {
    api: <T>(method: string, path: string, body?: unknown) => {
      const d = deferred<unknown>();
      calls.push({ method, path, body, resolve: d.resolve, reject: d.reject });
      return d.promise as Promise<T>;
    },
    unread: (_feed, delta) => (counters.unread += delta),
    starred: (delta) => (counters.starred += delta),
    recount: async () => {
      counters.recounts++;
    },
    markReadOnOpen: () => markReadOnOpen,
    sleep: async (seconds) => void slept.push(seconds),
  };
  const entries = createEntries(io);
  ioByHarness.set(entries, io);
  /** The pending call whose path contains `part`. */
  const call = (part: string) => {
    const c = calls.find((x) => `${x.method} ${x.path}`.includes(part));
    assert.ok(c, `no call matching ${part}: ${calls.map((x) => `${x.method} ${x.path}`).join(', ')}`);
    calls.splice(calls.indexOf(c), 1);
    return c;
  };
  return { entries, call, calls, counters, slept };
}

test('load: the first page arrives and the list is ready', async () => {
  const { entries, call } = harness();
  const done = entries.load({ view: 'unread' });
  assert.equal(entries.list.is, 'loading');
  call('GET /entries?view=unread').resolve(page([1, 2], 'c2'));
  await done;
  assert.equal(entries.list.is, 'ready');
  assert.deepEqual(entries.items.map((e) => e.id), [1, 2]);
  assert.equal(entries.next, 'c2');
  assert.equal(entries.newest, 'newest');
});

test('load: the answer for a scope the reader has left never replaces the current list', async () => {
  const { entries, call } = harness();
  const a = entries.load({ view: 'all', feedId: 1 });
  const b = entries.load({ view: 'all', feedId: 2 });
  call('feed_id=2').resolve(page([20, 21]));
  await b;
  call('feed_id=1').resolve(page([10, 11]));
  await a;
  assert.deepEqual(entries.scope, { view: 'all', feedId: 2 });
  assert.deepEqual(entries.items.map((e) => e.id), [20, 21]);
  assert.equal(entries.list.is, 'ready');
});

test('load: a failure is a state of its own and keeps the error as thrown', async () => {
  const { entries, call } = harness();
  const done = entries.load({ view: 'unread' });
  const boom = new Error('boom');
  call('GET /entries').reject(boom);
  await done;
  assert.deepEqual(entries.list, { is: 'failed', error: boom });
});

test('reload: the items stay on screen while the same scope loads again', async () => {
  const { entries, call } = harness();
  const first = entries.load({ view: 'unread' });
  call('GET /entries').resolve(page([1, 2]));
  await first;
  const again = entries.load({ view: 'unread' }, true);
  assert.equal(entries.list.is, 'reloading');
  assert.equal(entries.items.length, 2);
  call('GET /entries').resolve(page([3]));
  await again;
  assert.deepEqual(entries.items.map((e) => e.id), [3]);
});

test('more: the next page is appended once, without entries already listed', async () => {
  const { entries, call, calls } = harness();
  const first = entries.load({ view: 'all' });
  call('GET /entries').resolve(page([1, 2], 'c2'));
  await first;
  const more = entries.more();
  assert.equal(entries.list.is, 'more');
  void entries.more(); // a second request while one is on its way is ignored
  assert.equal(calls.length, 1);
  call('cursor=c2').resolve(page([2, 3]));
  await more;
  assert.deepEqual(entries.items.map((e) => e.id), [1, 2, 3]);
  assert.equal(entries.next, null);
  assert.equal(entries.list.is, 'ready');
});

test('more: a failed page keeps the list and can be asked for again', async () => {
  const { entries, call } = harness();
  const first = entries.load({ view: 'all' });
  call('GET /entries').resolve(page([1], 'c2'));
  await first;
  const more = entries.more();
  call('cursor=c2').reject(new Error('offline'));
  await more;
  assert.equal(entries.list.is, 'more-failed');
  assert.equal(entries.items.length, 1);
  const retry = entries.more();
  call('cursor=c2').resolve(page([2]));
  await retry;
  assert.deepEqual(entries.items.map((e) => e.id), [1, 2]);
});

test('more: a page that arrives after the scope changed is dropped', async () => {
  const { entries, call } = harness();
  const first = entries.load({ view: 'all' });
  call('GET /entries').resolve(page([1], 'c2'));
  await first;
  const more = entries.more();
  const other = entries.load({ view: 'starred' });
  call('view=starred').resolve(page([9]));
  await other;
  call('cursor=c2').resolve(page([2]));
  await more;
  assert.deepEqual(entries.items.map((e) => e.id), [9]);
});

test('open: loading, then ready; moving the highlight meanwhile does not lose the article', async () => {
  const { entries, call } = harness();
  const done = entries.open(5);
  assert.deepEqual(entries.detail, { is: 'loading', id: 5 });
  entries.selectedId = 6; // n / p while the article is on its way
  call('GET /entries/5').resolve(entry(5));
  await done;
  assert.equal(entries.detailOf(5)?.id, 5);
});

test('open: of two articles opened in a row, only the last one is shown', async () => {
  const { entries, call } = harness();
  const a = entries.open(5);
  const b = entries.open(6);
  call('GET /entries/6').resolve(entry(6));
  await b;
  call('GET /entries/5').resolve(entry(5));
  await a;
  assert.equal(entries.detailOf(6)?.id, 6);
  assert.equal(entries.detailOf(5), null);
});

test('open: a failure names the entry that could not be loaded', async () => {
  const { entries, call } = harness();
  const done = entries.open(5);
  const gone = new Error('gone');
  call('GET /entries/5').reject(gone);
  await done;
  assert.deepEqual(entries.detail, { is: 'failed', id: 5, error: gone });
});

test('open: closing while the article loads drops the answer', async () => {
  const { entries, call } = harness();
  const done = entries.open(5);
  entries.close();
  call('GET /entries/5').resolve(entry(5));
  await done;
  assert.deepEqual(entries.detail, { is: 'none' });
});

test('open: marks the entry read when the setting says so, and a refusal leaves it open and unread', async () => {
  const { entries, call, counters } = harness(true);
  const first = entries.load({ view: 'unread' });
  call('GET /entries?').resolve(page([5]));
  await first;
  const done = entries.open(5);
  call('GET /entries/5').resolve(entry(5));
  await tick();
  assert.equal(entries.find(5)?.read, true);
  assert.equal(counters.unread, 9);
  call('PATCH /entries/5').reject(new Error('no'));
  await done;
  assert.equal(entries.detailOf(5)?.id, 5);
  assert.equal(entries.find(5)?.read, false);
  assert.equal(counters.unread, 10);
});

test('full text: fetched for the open entry, then shown', async () => {
  const { entries, call } = harness();
  const opened = entries.open(5);
  call('GET /entries/5').resolve(entry(5));
  await opened;
  const done = entries.toggleFull();
  assert.equal(entries.full.is, 'fetching');
  call('POST /entries/5/fulltext').resolve(entry(5, { full_html: '<p>all of it</p>' }));
  await done;
  assert.equal(entries.full.is, 'idle');
  assert.equal(entries.detailOf(5)?.full_html, '<p>all of it</p>');
  assert.equal(entries.showFull, true);
  await entries.toggleFull(); // now it only switches between the two texts
  assert.equal(entries.showFull, false);
});

test('full text: the next entry is not busy with the previous entry\'s fetch, and that answer is dropped', async () => {
  const { entries, call } = harness();
  const a = entries.open(5);
  call('GET /entries/5').resolve(entry(5));
  await a;
  const fetching = entries.toggleFull();
  const b = entries.open(6);
  assert.equal(entries.full.is, 'idle');
  call('GET /entries/6').resolve(entry(6));
  await b;
  call('POST /entries/5/fulltext').resolve(entry(5, { full_html: '<p>five</p>' }));
  await fetching;
  assert.equal(entries.detailOf(6)?.full_html, null);
  assert.equal(entries.full.is, 'idle');
});

test('full text: a failure is kept until the next attempt', async () => {
  const { entries, call } = harness();
  const opened = entries.open(5);
  call('GET /entries/5').resolve(entry(5));
  await opened;
  const done = entries.toggleFull();
  const err = new Error('HTTP 403');
  call('POST /entries/5/fulltext').reject(err);
  await done;
  assert.deepEqual(entries.full, { is: 'failed', error: err });
});

test('read: changes at once, and is taken back with the counters read again when the server refuses', async () => {
  const { entries, call, counters } = harness();
  const first = entries.load({ view: 'unread' });
  call('GET /entries').resolve(page([1]));
  await first;
  const done = entries.setRead(1, true);
  assert.equal(entries.find(1)?.read, true);
  assert.equal(counters.unread, 9);
  call('PATCH /entries/1').reject(new Error('no'));
  await assert.rejects(done);
  assert.equal(entries.find(1)?.read, false);
  assert.equal(counters.unread, 10);
  assert.equal(counters.recounts, 1);
});

test('read: a refusal of a change that a newer one replaced does not undo the newer one', async () => {
  const { entries, call, calls, counters } = harness();
  const first = entries.load({ view: 'unread' });
  call('GET /entries').resolve(page([1]));
  await first;
  const on = entries.setRead(1, true);
  const off = entries.setRead(1, false);
  // one request at a time: the second change waits for the answer to the first
  await tick();
  const patchOn = call('PATCH /entries/1');
  assert.deepEqual(patchOn.body, { read: true });
  assert.equal(calls.length, 0);
  patchOn.reject(new Error('no'));
  await on;
  await off;
  // the server never had `read`, and the screen says unread: nothing more is sent
  assert.equal(calls.length, 0);
  assert.equal(entries.find(1)?.read, false);
  assert.equal(counters.unread, 10);
});

test('read: a double toggle while offline never inverts what is shown, and the counters agree with it', async () => {
  const { entries, call, calls, counters } = harness();
  const first = entries.load({ view: 'unread' });
  call('GET /entries').resolve(page([1]));
  await first;
  const a = entries.setRead(1, true);
  const b = entries.setRead(1, false);
  const c = entries.setRead(1, true);
  assert.equal(entries.find(1)?.read, true);
  assert.equal(counters.unread, 9);
  await tick();
  call('PATCH /entries/1').reject(new Error('offline'));
  await assert.doesNotReject(a);
  await tick();
  // the change that is on screen is still sent
  const last = call('PATCH /entries/1');
  assert.deepEqual(last.body, { read: true });
  last.reject(new Error('offline'));
  await assert.rejects(c);
  await b;
  assert.equal(calls.length, 0);
  // what the server last confirmed is back: unread, and counted once
  assert.equal(entries.find(1)?.read, false);
  assert.equal(counters.unread, 10);
});

test('read: changes are sent in order, so the server ends with the last one', async () => {
  const { entries, call, counters } = harness();
  const first = entries.load({ view: 'unread' });
  call('GET /entries').resolve(page([1]));
  await first;
  const on = entries.setRead(1, true);
  const off = entries.setRead(1, false);
  const onAgain = entries.setRead(1, true);
  await tick();
  call('PATCH /entries/1').resolve(undefined);
  await on;
  await off;
  await onAgain;
  // `false` was replaced before it was sent, and the server already has `true`
  assert.equal(entries.find(1)?.read, true);
  assert.equal(counters.unread, 9);
  // a later change starts from what the server confirmed
  void entries.setRead(1, false);
  await tick();
  assert.deepEqual(call('PATCH /entries/1').body, { read: false });
});

test('read and star of one entry are separate: one does not wait for the other', async () => {
  const { entries, call } = harness();
  const first = entries.load({ view: 'all' });
  call('GET /entries').resolve(page([1]));
  await first;
  void entries.setRead(1, true);
  void entries.setStarred(1, true);
  await tick();
  const a = call('PATCH /entries/1');
  const b = call('PATCH /entries/1');
  assert.deepEqual([a.body, b.body], [{ read: true }, { starred: true }]);
});

test('star: counted separately from unread', async () => {
  const { entries, call, counters } = harness();
  const first = entries.load({ view: 'all' });
  call('GET /entries').resolve(page([1]));
  await first;
  const done = entries.setStarred(1, true);
  call('PATCH /entries/1').resolve(undefined);
  await done;
  assert.equal(entries.find(1)?.starred, true);
  assert.deepEqual([counters.starred, counters.unread], [1, 10]);
});

for (const failure of [false, true]) {
  test(`full text: ignores an old ${failure ? 'error' : 'answer'} after reopening the same entry`, async () => {
    const { entries, call } = harness();
    const open = entries.open(1);
    call('GET /entries/1').resolve(entry(1));
    await open;
    const old = entries.toggleFull();
    const stale = call('POST /entries/1/fulltext');
    entries.close();
    const reopen = entries.open(1);
    call('GET /entries/1').resolve(entry(1));
    await reopen;
    const current = entries.toggleFull();
    const fresh = call('POST /entries/1/fulltext');

    if (failure) stale.reject(new Error('old failure'));
    else stale.resolve(entry(1, { full_html: 'old' }));
    await old;
    assert.equal(entries.full.is, 'fetching');
    assert.equal(entries.detailOf(1)?.full_html, null);

    fresh.resolve(entry(1, { full_html: 'current' }));
    await current;
    assert.equal(entries.detailOf(1)?.full_html, 'current');
  });
}

test('mark all read: reconciles counters without marking the new scope or article', async () => {
  const { entries, call, counters } = harness();
  const first = entries.load({ view: 'unread', feedId: 1 });
  call('GET /entries?').resolve(page([1]));
  await first;
  const marked = entries.markAllRead();

  const next = entries.load({ view: 'unread', feedId: 2 });
  call('GET /entries?').resolve(page([2]));
  await next;
  const article = entries.open(2);
  call('GET /entries/2').resolve(entry(2));
  await article;

  call('POST /entries/mark-read').resolve({ marked: 1 });
  assert.equal(await marked, 1);
  assert.equal(entries.find(2)?.read, false);
  assert.equal(entries.detailOf(2)?.read, false);
  assert.equal(counters.recounts, 1);
});

test('reset discards the entries and ignores a pending read rollback', async () => {
  const { entries, call, counters } = harness();
  const list = entries.load({ view: 'unread' });
  call('GET /entries?').resolve(page([1]));
  await list;
  const pending = entries.setRead(1, true);
  entries.reset();
  call('PATCH /entries/1').reject(new Error('expired'));
  await pending;
  assert.deepEqual(entries.items, []);
  assert.equal(counters.unread, 9);
  assert.equal(counters.recounts, 0);
});

test('mark all read: sends the scope and the newest position seen, then every listed entry is read', async () => {
  const { entries, call, counters } = harness();
  const first = entries.load({ view: 'unread', folderId: 3 });
  call('GET /entries').resolve(page([1, 2]));
  await first;
  const done = entries.markAllRead();
  const post = call('POST /entries/mark-read');
  assert.deepEqual(post.body, { scope: { view: 'unread', feed_id: null, folder_id: 3 }, before: 'newest' });
  post.resolve({ marked: 2 });
  assert.equal(await done, 2);
  assert.ok(entries.items.every((e) => e.read));
  assert.equal(counters.recounts, 1);
});

test('find and indexOf follow the list through every page, reload and reset', async () => {
  const { entries, call } = harness();
  const first = entries.load({ view: 'all' });
  call('GET /entries').resolve(page([5, 6], 'c2'));
  await first;
  assert.equal(entries.indexOf(6), 1);
  assert.equal(entries.indexOf(7), -1);
  assert.equal(entries.indexOf(null), -1);
  assert.equal(entries.find(7), undefined);
  const more = entries.more();
  call('cursor=c2').resolve(page([6, 7, 8], 'c3'));
  await more;
  // the repeated 6 keeps its place; 7 and 8 sit right after it
  assert.deepEqual([5, 6, 7, 8].map((id) => entries.indexOf(id)), [0, 1, 2, 3]);
  assert.equal(entries.find(8), entries.items[3]);
  // a list reloaded in place forgets the old positions
  const again = entries.load({ view: 'all' }, true);
  call('GET /entries').resolve(page([8, 9]));
  await again;
  assert.deepEqual([5, 8, 9].map((id) => entries.indexOf(id)), [-1, 0, 1]);
  entries.reset();
  assert.equal(entries.indexOf(8), -1);
  assert.equal(entries.find(9), undefined);
});

test('more: a page of only known entries adds nothing, and a late page keeps the positions after it', async () => {
  const { entries, call } = harness();
  const first = entries.load({ view: 'all' });
  call('GET /entries').resolve(page([1, 2], 'c2'));
  await first;
  const dup = entries.more();
  call('cursor=c2').resolve(page([1, 2], 'c3'));
  await dup;
  assert.equal(entries.items.length, 2);
  const next = entries.more();
  call('cursor=c3').resolve(page([3]));
  await next;
  assert.equal(entries.indexOf(3), 2);
  assert.equal(entries.find(3)?.id, 3);
});

test('mark all read: nothing is sent while the list is loading or has failed', async () => {
  const { entries, call, calls } = harness();
  const first = entries.load({ view: 'unread' });
  assert.equal(entries.canMarkAll(), false);
  assert.equal(await entries.markAllRead(), 0);
  assert.equal(calls.filter((c) => c.path.includes('mark-read')).length, 0);
  call('GET /entries').reject(new Error('offline'));
  await first;
  assert.equal(entries.canMarkAll(), false);
  assert.equal(await entries.markAllRead(), 0);
  assert.equal(calls.length, 0);
});

test('mark all read: the open article is marked only when it is in the scope', async () => {
  const folderOf = (feedId: number): number | null => (feedId === 1 ? 3 : null);
  for (const [scope, feedId, read] of [
    [{ view: 'unread', feedId: 1 }, 9, false],
    [{ view: 'unread', feedId: 9 }, 9, true],
    [{ view: 'unread', folderId: 3 }, 9, false],
    [{ view: 'unread', folderId: 3 }, 1, true],
    [{ view: 'unread' }, 9, true],
  ] as const) {
    const h = harness();
    const io = { folderOf };
    const entries = createEntries({ ...ioOf(h), ...io });
    const list = entries.load(scope);
    h.call('GET /entries?').resolve(page([1]));
    await list;
    // opened by its address: not in the list
    const article = entries.open(50);
    h.call('GET /entries/50').resolve(entry(50, { feed_id: feedId }));
    await article;
    const done = entries.markAllRead();
    h.call('POST /entries/mark-read').resolve({ marked: 1 });
    await done;
    assert.equal(entries.detailOf(50)?.read, read, JSON.stringify(scope));
  }
});

test('F-04a: slow load or more never reverts an in-flight optimistic read or star', async () => {
  const { entries, call } = harness();
  const first = entries.load({ view: 'all' });
  call('GET /entries?').resolve(page([1, 2], 'c2'));
  await first;

  // User marks 1 read and stars 2 while a reload and a page load arrive with older server state
  const mark1 = entries.setRead(1, true);
  const star2 = entries.setStarred(2, true);
  assert.equal(entries.find(1)?.read, true);
  assert.equal(entries.find(2)?.starred, true);

  const reload = entries.load({ view: 'all' }, true);
  call('GET /entries?view=all').resolve(page([1, 2], 'c2'));
  await reload;
  assert.equal(entries.find(1)?.read, true);
  assert.equal(entries.find(2)?.starred, true);

  // Also when `more()` appends an entry that already has an in-flight detail mutation
  const open3 = entries.open(3);
  call('GET /entries/3').resolve(entry(3));
  await open3;
  const star3 = entries.setStarred(3, true);
  const more = entries.more();
  call('cursor=c2').resolve(page([3]));
  await more;
  assert.equal(entries.find(3)?.starred, true);

  call('PATCH /entries/1').resolve(undefined);
  call('PATCH /entries/2').resolve(undefined);
  call('PATCH /entries/3').resolve(undefined);
  await Promise.all([mark1, star2, star3]);
});

test('F-04b: slow open never reverts an in-flight optimistic star or read from the list', async () => {
  const { entries, call } = harness();
  const first = entries.load({ view: 'all' });
  call('GET /entries?').resolve(page([5]));
  await first;

  const opening = entries.open(5);
  const star = entries.setStarred(5, true);
  const read = entries.setRead(5, true);
  // Detail arrives with stale server values (before the PATCHes finished)
  call('GET /entries/5').resolve(entry(5, { read: false, starred: false }));
  await opening;
  assert.equal(entries.detailOf(5)?.starred, true);
  assert.equal(entries.detailOf(5)?.read, true);

  call('PATCH /entries/5').resolve(undefined);
  call('PATCH /entries/5').resolve(undefined);
  await Promise.all([star, read]);
});

test('a slow list and detail cannot overwrite a PATCH that finished while both were loading', async () => {
  const { entries, call } = harness();
  const first = entries.load({ view: 'all' });
  call('GET /entries?').resolve(page([1]));
  await first;
  const opening = entries.open(1);
  const star = entries.setStarred(1, true);
  const reload = entries.load({ view: 'all' }, true);
  call('PATCH /entries/1').resolve(undefined);
  await star;
  await tick();
  call('GET /entries/1').resolve(entry(1));
  call('GET /entries?').resolve(page([1]));
  await Promise.all([opening, reload]);
  assert.equal(entries.detailOf(1)?.starred, true);
  assert.equal(entries.find(1)?.starred, true);
});

test('F-04c: markAllRead drops stale in-flight more() pages instead of appending unread items', async () => {
  const { entries, call } = harness();
  const first = entries.load({ view: 'all' });
  call('GET /entries?').resolve(page([1], 'c2'));
  await first;

  const more = entries.more();
  const markAll = entries.markAllRead();
  call('POST /entries/mark-read').resolve({ marked: 2 });
  await markAll;
  assert.equal(entries.items[0]?.read, true);
  assert.equal(entries.list.is, 'ready');

  // Stale `more()` resolves after `markAllRead()` succeeded with older `read: false` items
  call('cursor=c2').resolve(page([2]));
  await more;
  assert.deepEqual(entries.items.map((e) => e.id), [1]);
  assert.equal(entries.list.is, 'ready');
});

test('F-04d: a failing in-flight setRead cannot revert an entry to unread after markAllRead succeeded', async () => {
  const { entries, call } = harness();
  const first = entries.load({ view: 'all' });
  call('GET /entries?').resolve(page([1, 2]));
  await first;

  const pendingRead = entries.setRead(1, true);
  const markAll = entries.markAllRead();
  call('POST /entries/mark-read').resolve({ marked: 2 });
  await markAll;
  assert.equal(entries.find(1)?.read, true);

  // The earlier PATCH fails after markAllRead already marked everything read on the server
  call('PATCH /entries/1').reject(new Error('network blip'));
  await assert.doesNotReject(pendingRead);
  assert.equal(entries.find(1)?.read, true);
});

test('F-03 & F-13: activeEntryId picks a single cursor highlight and refreshKey tracks feed across Unread/All toggles', () => {
  assert.equal(activeEntryId(null, null), null);
  assert.equal(activeEntryId(null, 5), 5);
  assert.equal(activeEntryId(7, 5), 7);
  assert.equal(activeEntryId(5, null), 5);

  assert.equal(refreshKey({ view: 'all', feedId: 9 }), 'feed:9');
  assert.equal(refreshKey({ view: 'unread', feedId: 9 }), 'feed:9');
  assert.notEqual(refreshKey({ view: 'unread', folderId: 2 }), refreshKey({ view: 'all', folderId: 2 }));
});

const translation = (body: 'content' | 'full' = 'content') => ({
  title: '标题',
  parts: [{ html: '<p>正文</p>', translated: true, chars: 0 }],
  pending: 0,
  target: 'zh-Hans',
  provider: 'azure' as const,
  body,
  stale: false,
  model_changed: false,
  created_at: 1,
});

test('translate: the body that is shown is sent, the answer is kept and shown, then the button switches back', async () => {
  const { entries, call } = harness();
  const first = entries.load({ view: 'all' });
  call('GET /entries').resolve(page([5]));
  await first;
  const opened = entries.open(5);
  call('GET /entries/5').resolve(entry(5));
  await opened;
  const done = entries.toggleTranslation();
  assert.equal(entries.tr.is, 'translating');
  const c = call('POST /entries/5/translation');
  assert.deepEqual(c.body, { body: 'content', force: false, at: 0 });
  c.resolve(translation());
  await done;
  assert.equal(entries.tr.is, 'idle');
  assert.equal(entries.translationOf(entries.detailOf(5))?.title, '标题');
  assert.equal(entries.find(5)?.title_translated, '标题');
  assert.equal(entries.showTr, true);
  // kept: switching needs no request
  await entries.toggleTranslation();
  assert.equal(entries.showTr, false);
  await entries.toggleTranslation();
  assert.equal(entries.showTr, true);
  // asked again (stale, or another model): a new one is requested even though one is kept
  const again = entries.toggleTranslation(true);
  const c2 = call('POST /entries/5/translation');
  assert.deepEqual(c2.body, { body: 'content', force: true, at: 0 });
  c2.resolve({ ...translation(), model: 'm-2', title: '标题二' });
  await again;
  assert.equal(entries.translationOf(entries.detailOf(5))?.model, 'm-2');
});

test('translate: a translation of the other body is not shown, and a failure is kept until the next attempt', async () => {
  const { entries, call } = harness();
  const opened = entries.open(5);
  call('GET /entries/5').resolve(entry(5, { translation: translation('full') }));
  await opened;
  // the feed's text is shown: the kept translation of the full text does not apply to it
  assert.equal(entries.translationOf(entries.detailOf(5)), null);
  const done = entries.toggleTranslation();
  const err = new Error('HTTP 429');
  call('POST /entries/5/translation').reject(err);
  await done;
  assert.deepEqual(entries.tr, { is: 'failed', error: err });
});

const parts = (done: boolean[]) => done.map((translated, i) => ({ html: `<p>${i}</p>`, translated, chars: translated ? 0 : 100 }));
const inParts = (...done: boolean[]) => ({ ...translation(), parts: parts(done), pending: done.filter((x) => !x).length });
const failure = (code: string, retryAfter: number | null = null) => Object.assign(new Error(code), { code, retryAfter });
/** Every part 1000 px high in a 500 px window at `top`. */
const at = (n: number, top = 0) => ({ height: 500, parts: Array.from({ length: n }, (_, i) => ({ top: i * 1000 - top, bottom: (i + 1) * 1000 - top })) });
const still = { speed: 0, up: false, downAt: -Infinity, top: 0, at: 0 };

/** An entry whose translation has these parts done, open. */
async function opened(...done: boolean[]) {
  const h = harness();
  const o = h.entries.open(5);
  h.call('GET /entries/5').resolve(entry(5, { translation: inParts(...done) }));
  await o;
  const { entries } = h;
  const next = (top = 0, hidden = false) => entries.partToAsk(at(done.length, top), still, 0, hidden);
  const state = () => entries.translationOf(entries.detailOf(5))!.parts.map((p) => p.translated);
  return { ...h, next, state };
}

test('parts: a start leads to the next part, whose answer goes in its place', async () => {
  const { entries, call, next, state } = await opened(false, false, false, false);
  const started = entries.toggleTranslation(true, 0.3);
  assert.equal(next(), null, 'nothing beside the start');
  call('POST /entries/5/translation').resolve({ ...inParts(false, true, false, false), elapsed_ms: 500 });
  await started;
  // looking at the second part; the third comes along though it is not near
  assert.deepEqual(next(1000), { idx: 2, ahead: true });
  const asked = entries.translatePart({ idx: 2, ahead: true });
  const c = call('POST /entries/5/translation');
  assert.deepEqual(c.body, { body: 'content', part: 2, ahead: true });
  assert.equal(next(1000), null, 'one at a time');
  const first = entries.detailOf(5)!.translation!.parts[1];
  c.resolve({ ...inParts(), pending: 2, part: { idx: 2, html: '<p>二</p>' }, elapsed_ms: 900 });
  await asked;
  assert.deepEqual(state(), [false, true, true, false]);
  assert.equal(entries.detailOf(5)!.translation!.pending, 2);
  assert.equal(entries.detailOf(5)!.translation!.parts[1], first, 'the others are untouched');
  assert.equal(next(1000), null, 'standing still: no further');
  assert.deepEqual(next(3000), { idx: 3, ahead: false });
});

test('parts: a problem with one part leaves the others going; one with the service stops', async () => {
  const { entries, call, next } = await opened(true, false, false);
  let asked = entries.translatePart({ idx: 1, ahead: false });
  call('POST').reject(failure('translation_mismatch'));
  await asked;
  assert.ok(1 in entries.parts.failed);
  assert.deepEqual(next(1000), { idx: 2, ahead: true }, 'the failed one waits for the reader');
  asked = entries.translatePart({ idx: 2, ahead: true });
  call('POST').reject(failure('translation_failed'));
  await asked;
  assert.equal(entries.parts.stopped?.idx, 2);
  assert.equal(next(2000), null);
  asked = entries.retryPart(2);
  assert.equal(entries.parts.stopped, null);
  call('POST').resolve({ ...inParts(), pending: 1, part: { idx: 2, html: 'x' } });
  await asked;
  assert.equal(next(1000), null);
});

test('parts: a rate limit is waited out once, by the reader', async () => {
  const { entries, call, slept } = await opened(true, false);
  const asked = entries.translatePart({ idx: 1, ahead: false });
  call('POST').reject(failure('translation_rate_limited', 3));
  await tick();
  assert.deepEqual(slept, [1, 1, 1]);
  call('POST').reject(failure('translation_rate_limited', 3));
  await asked;
  assert.equal(entries.parts.stopped?.idx, 1);
  // longer than is worth waiting
  const again = entries.retryPart(1);
  call('POST').reject(failure('translation_rate_limited', 60));
  await again;
  assert.deepEqual([slept.length, entries.parts.stopped?.idx], [3, 1]);
});

test('parts: a busy server is asked again, except for a part nobody waits for', async () => {
  const { entries, call, calls, slept } = await opened(true, false);
  let asked = entries.translatePart({ idx: 1, ahead: true });
  call('POST').reject(failure('busy'));
  await asked;
  assert.deepEqual([entries.parts.busy, calls.length, slept], [null, 0, [2]]);
  asked = entries.translatePart({ idx: 1, ahead: false });
  call('POST').reject(failure('busy'));
  await tick();
  call('POST').resolve({ ...inParts(), pending: 0, parts: [{ html: '<p>all</p>', translated: true, chars: 0 }] });
  await asked;
  // completed elsewhere: the whole
  assert.deepEqual(entries.detailOf(5)!.translation!.parts.map((p) => p.html), ['<p>all</p>']);
});

test('parts: the rest is translated in order, also in a hidden tab, until paused', async () => {
  const { entries, next } = await opened(true, false, false);
  assert.equal(next(1000, true), null, 'nothing ahead of a reader who is not there');
  entries.translateRest(true);
  assert.deepEqual(next(0, true), { idx: 1, ahead: false });
  entries.translateRest(false);
  assert.equal(next(0, true), null);
  // the original is shown: nothing is asked for
  entries.translateRest(true);
  await entries.toggleTranslation();
  assert.deepEqual([entries.showTr, entries.parts.all, next(1000)], [false, false, null]);
});

test('parts: an article that changed is read again; one that was left gets no late answer', async () => {
  const { entries, call, next } = await opened(true, false);
  let asked = entries.translatePart({ idx: 1, ahead: false });
  call('POST').reject(failure('stale'));
  await tick();
  call('GET /entries/5').resolve(entry(5, { title: 'new', translation: { ...inParts(), pending: 1, stale: true } }));
  await asked;
  assert.deepEqual([entries.detailOf(5)!.title, next(1000), entries.parts.busy], ['new', null, null]);
  // nothing of it can be shown: the button starts a new one
  const started = entries.toggleTranslation();
  call('POST').resolve(inParts(true, false));
  await started;
  asked = entries.translatePart({ idx: 1, ahead: false });
  const late = call('POST');
  entries.close();
  late.resolve({ ...inParts(), part: { idx: 1, html: 'x' } });
  await asked;
  assert.equal(entries.parts.busy, null);
});
