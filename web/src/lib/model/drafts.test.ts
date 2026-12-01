import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createDrafts, known } from './drafts.ts';

type Forms = { general: { page_size: number }; public: { title: string } };

test('a section that is left with unsaved changes finds them when it is opened again', () => {
  const drafts = createDrafts<Forms>();
  assert.equal(drafts.any(), false);
  const form = { page_size: 20 };
  drafts.keep('general', form);
  // the same form, not a copy: what was typed last is what comes back
  assert.equal(drafts.kept.general, form);
  assert.equal('public' in drafts.kept, false);
  assert.equal(drafts.any(), true);
});

test('saving or discarding leaves nothing waiting, and the other sections keep theirs', () => {
  const drafts = createDrafts<Forms>();
  drafts.keep('general', { page_size: 20 });
  drafts.keep('public', { title: 'Reading list' });
  drafts.keep('general', null);
  assert.equal('general' in drafts.kept, false);
  assert.deepEqual(drafts.kept.public, { title: 'Reading list' });
  assert.equal(drafts.any(), true);
  drafts.keep('public', null);
  assert.equal(drafts.any(), false);
  // reporting "nothing unsaved" twice is not an error
  drafts.keep('public', null);
  assert.equal(drafts.any(), false);
});

test('signing out leaves nothing for whoever signs in next', () => {
  const drafts = createDrafts<Forms>();
  drafts.keep('general', { page_size: 20 });
  drafts.keep('public', { title: 'Reading list' });
  drafts.clear();
  assert.deepEqual(drafts.kept, {});
  assert.equal(drafts.any(), false);
});

test('a form that waited does not name what was deleted meanwhile', () => {
  // a folder is ticked on the public page, not saved, then deleted on the folders page: saving the form as it
  // was would be refused by the server, and the page has no row left to untick
  const folders = [{ id: 1 }, { id: 3 }];
  assert.deepEqual(known([3, 2, 1], folders), [3, 1]);
  assert.deepEqual(known([2], folders), []);
  assert.deepEqual(known([], folders), []);
  assert.deepEqual(known([1], []), []);
});
