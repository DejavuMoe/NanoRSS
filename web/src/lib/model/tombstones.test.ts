import assert from 'node:assert/strict';
import { test } from 'node:test';
import { blocks, live, merged } from './tombstones.ts';

const feed = (id: number, title = `Feed ${id}`, created_at = 100 + id) => ({ id, title, created_at });
const ids = (list: { id: number }[]): number[] => list.map((f) => f.id);
const gone = (...feeds: { id: number; created_at: number }[]) => new Map(feeds.map((f) => [f.id, f.created_at]));

test('a late reply about an unsubscribed feed does not bring it back', () => {
  const g = gone(feed(2));
  // feed 2 was edited, the answer is slow; meanwhile it is unsubscribed
  const now = live([feed(1), feed(2), feed(3)], g);
  assert.deepEqual(ids(merged(now, [feed(2, 'Renamed')], g)), [1, 3]);
  // a bulk answer naming several feeds: the unsubscribed one is dropped, the others are updated
  assert.deepEqual(merged(now, [feed(1, 'A'), feed(2, 'B'), feed(3, 'C')], g), [feed(1, 'A'), feed(3, 'C')]);
});

test('a feed that was not unsubscribed is updated in place, and a new one is added', () => {
  assert.deepEqual(merged([feed(1), feed(2)], [feed(2, 'B'), feed(4)], gone(feed(9))), [feed(1), feed(2, 'B'), feed(4)]);
});

test('a list asked for before the feed went still names it: the feed stays out', () => {
  assert.deepEqual(ids(live([feed(1), feed(2)], gone(feed(2)))), [1]);
});

test('nothing unsubscribed: every feed stays, in order', () => {
  assert.deepEqual(ids(live([feed(3), feed(1)], gone())), [3, 1]);
  assert.deepEqual(ids(merged([feed(3)], [feed(1)], gone())), [3, 1]);
});

test('a reloaded list (an OPML import) shows a new feed that took the id of an unsubscribed one', () => {
  // the server reuses the id of the newest feed once it is gone
  const a = feed(7, 'A', 1000);
  const b = feed(7, 'B', 2000);
  const g = gone(a);
  assert.equal(blocks(g, a), true);
  assert.equal(blocks(g, b), false);
  // the list as the server sends it after the import: B has A's id, a newer `created_at`
  assert.deepEqual(live([feed(1), b], g), [feed(1), b]);
  // the list asked for before the unsubscribe still names A: held back
  assert.deepEqual(live([feed(1), a], g), [feed(1)]);
});

test('a late reply about the unsubscribed feed is dropped even after a new feed took its id', () => {
  const a = feed(7, 'A', 1000);
  const b = feed(7, 'B', 2000);
  const g = gone(a);
  // B is subscribed (or imported) and shown
  const now = merged([feed(1)], [b], g);
  assert.deepEqual(now, [feed(1), b]);
  // the PATCH sent for A before it went answers now, with A's own `created_at` (and maybe a new address)
  assert.deepEqual(merged(now, [{ ...a, title: 'A renamed' }], g), now);
  assert.deepEqual(merged(now, [feed(7, 'B edited', 2000)], g), [feed(1), feed(7, 'B edited', 2000)]);
});
