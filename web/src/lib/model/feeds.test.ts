import assert from 'node:assert/strict';
import { test } from 'node:test';
import { groupKey, hasProblem, problemIds, shown } from './feeds.ts';

const feed = (id: number, over: Partial<{ title: string; url: string; folder_id: number | null; enabled: boolean; error_count: number }> = {}) => ({
  id,
  title: `Feed ${id}`,
  url: `https://example.test/${id}.xml`,
  folder_id: null,
  enabled: true,
  error_count: 0,
  ...over,
});
const ids = (list: { id: number }[]): number[] => list.map((f) => f.id);
const all = { query: '', folder: 'all', kept: null };

test('a problem is a paused feed or one whose last fetch failed', () => {
  assert.equal(hasProblem(feed(1)), false);
  assert.equal(hasProblem(feed(1, { enabled: false })), true);
  assert.equal(hasProblem(feed(1, { error_count: 3 })), true);
});

test('the problems tab starts from the feeds that have a problem when it is chosen', () => {
  const feeds = [feed(1), feed(2, { error_count: 1 }), feed(3, { enabled: false })];
  const kept = problemIds(feeds);
  assert.deepEqual([...kept], [2, 3]);
  assert.deepEqual(ids(shown(feeds, { ...all, kept })), [2, 3]);
});

test('a feed that recovers while the problems tab is open keeps its row', () => {
  const kept = problemIds([feed(1), feed(2, { error_count: 1 }), feed(3, { enabled: false })]);
  // 2 was refreshed and 3 resumed: both are fine now
  const now = [feed(1), feed(2), feed(3)];
  assert.deepEqual(ids(shown(now, { ...all, kept })), [2, 3]);
  // choosing the tab again starts over from what is broken now
  assert.deepEqual(ids(shown(now, { ...all, kept: problemIds(now) })), []);
});

test('a feed that breaks while the problems tab is open joins the list', () => {
  const kept = problemIds([feed(1), feed(2, { error_count: 1 })]);
  assert.deepEqual(ids(shown([feed(1, { error_count: 1 }), feed(2, { error_count: 1 })], { ...all, kept })), [1, 2]);
});

test('an unsubscribed feed leaves the problems tab with the rest of the lists', () => {
  const kept = problemIds([feed(1, { error_count: 1 }), feed(2, { error_count: 1 })]);
  assert.deepEqual(ids(shown([feed(2, { error_count: 1 })], { ...all, kept })), [2]);
});

test('the folder filter and the search box narrow whichever tab is open', () => {
  const rust = feed(1, { folder_id: 7, title: 'Rust Blog' });
  const weekly = feed(3, { title: 'Weekly', url: 'https://rust.example.test/feed' });
  const feeds = [rust, feed(2, { folder_id: 7, title: 'Go Blog', error_count: 2 }), weekly];
  assert.equal(groupKey(rust), '7');
  assert.equal(groupKey(weekly), 'none');
  assert.deepEqual(ids(shown(feeds, { ...all, folder: '7' })), [1, 2]);
  assert.deepEqual(ids(shown(feeds, { ...all, folder: 'none' })), [3]);
  // the query matches the title or the address, in any case, ignoring the spaces around it
  assert.deepEqual(ids(shown(feeds, { ...all, query: '  RUST ' })), [1, 3]);
  assert.deepEqual(ids(shown(feeds, { query: 'blog', folder: '7', kept: problemIds(feeds) })), [2]);
});
