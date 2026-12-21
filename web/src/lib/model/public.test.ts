import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Collection } from '../api/types';
import { mergePublic, NEW_PAGE, publicForm, revivedPage, samePage } from './public.ts';

const stored: Collection = {
  id: 1,
  slug: 'reading',
  title: 'Reading list',
  description: null,
  enabled: true,
  show_content: 'summary',
  hide_source_urls: true,
  noindex: true,
  publish_opml: false,
  publish_feeds: true,
  max_items: 50,
  zh_convert: 'off',
  translate_page: 'bilingual',
  translate_feeds: 'off',
  translate_fields: 'both',
  feed_ids: [4, 7],
  folder_ids: [2],
  created_at: 1_796_000_000,
  updated_at: 1_796_000_000,
};

test('the form holds what can be edited, with an empty description as an empty box', () => {
  const f = publicForm(stored);
  assert.equal(f.description, '');
  assert.equal('id' in f, false);
  assert.equal('updated_at' in f, false);
  assert.equal(samePage(f, publicForm(stored)), true);
});

test('editing the form leaves what it was made from alone', () => {
  // the lists are copied: a form sharing them would change the saved state with every tick, and the page
  // would never be unsaved
  const base = publicForm(stored);
  const f = publicForm(base);
  f.feed_ids.push(9);
  f.folder_ids.length = 0;
  assert.deepEqual(base.feed_ids, [4, 7]);
  assert.deepEqual(base.folder_ids, [2]);
  assert.deepEqual(stored.feed_ids, [4, 7]);
  assert.equal(samePage(f, base), false);
  assert.deepEqual(publicForm(NEW_PAGE), NEW_PAGE);
  assert.notEqual(publicForm(NEW_PAGE).feed_ids, NEW_PAGE.feed_ids);
});

test('unticking a feed and ticking it again is not a change', () => {
  const base = publicForm(stored);
  const f = publicForm(base);
  f.feed_ids = [7, 4];
  assert.equal(samePage(f, base), true);
  // comparing does not reorder what is on screen
  assert.deepEqual(f.feed_ids, [7, 4]);
  f.feed_ids = [7];
  assert.equal(samePage(f, base), false);
  assert.equal(samePage({ ...base, title: 'Other' }, base), false);
});

test('a form that waited comes back without the feeds and folders deleted meanwhile', () => {
  const kept = { ...publicForm(stored), title: 'Edited', feed_ids: [4, 7, 9], folder_ids: [2, 5] };
  const back = revivedPage(kept, [{ id: 4 }, { id: 9 }], [{ id: 5 }]);
  assert.deepEqual(back.feed_ids, [4, 9]);
  assert.deepEqual(back.folder_ids, [5]);
  // everything else is as it was typed
  assert.equal(back.title, 'Edited');
  // nothing was deleted: the same choices
  assert.equal(samePage(revivedPage(kept, [{ id: 4 }, { id: 7 }, { id: 9 }], [{ id: 2 }, { id: 5 }]), kept), true);
});

test('F-10: mergePublic preserves edits made while a save was in flight', () => {
  const sent = { ...publicForm(stored), title: 'Sent title', description: '  trimmed  ' };
  const saved = publicForm({ ...stored, title: 'Sent title', description: 'trimmed' });
  // No concurrent edit: takes server-normalized saved values
  assert.deepEqual(mergePublic(sent, sent, saved), saved);
  // User toggled noindex and ticked feed 9 while save was in flight: preserved
  const current = { ...sent, noindex: false, feed_ids: [4, 7, 9] };
  const merged = mergePublic(current, sent, saved);
  assert.equal(merged.noindex, false);
  assert.deepEqual(merged.feed_ids, [4, 7, 9]);
  assert.equal(merged.description, 'trimmed');
  assert.equal(merged.title, 'Sent title');
});

test('the language settings are part of the form and survive a save made while they changed', () => {
  const sent = publicForm(stored);
  const current = { ...publicForm(stored), translate_feeds: 'replace' as const };
  const saved = { ...publicForm(stored), zh_convert: 'follow' as const };
  const merged = mergePublic(current, sent, saved);
  assert.equal(merged.translate_feeds, 'replace');
  assert.equal(merged.zh_convert, 'follow');
  assert.equal(samePage(current, sent), false);
});
