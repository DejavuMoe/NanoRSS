import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createTouched, mergeDescribedBy } from './fields.ts';

test('a check that waited for a press runs only if its field is still touched', () => {
  const t = createTouched();
  t.touch('name');
  const later = t.still('name');
  assert.equal(later(), true);
  // the press submitted the form and it was reset: no "required" error flashes on the emptied field
  t.reset();
  assert.equal(later(), false);
  // touched again after the reset: a check made before it is still void
  t.touch('name');
  assert.equal(later(), false);
  assert.equal(t.still('name')(), true);
});

test('a field that was never changed is not checked when it is left', () => {
  const t = createTouched();
  assert.equal(t.has('name'), false);
  assert.equal(t.still('name')(), false);
});

test('F-06: untouch clears one field without resetting other touched fields', () => {
  const t = createTouched();
  t.touch('ef-interval');
  t.touch('ef-url');
  const checkInterval = t.still('ef-interval');
  t.untouch('ef-interval');
  assert.equal(t.has('ef-interval'), false);
  assert.equal(checkInterval(), false);
  assert.equal(t.has('ef-url'), true);
});

test('F-15: mergeDescribedBy preserves dynamic external ids instead of caching an empty initial attribute', () => {
  // Initially empty (e.g. Login password before first failed attempt)
  assert.equal(mergeDescribedBy(null, 'l-pass', false, false), '');
  // Later the form attaches login-err dynamically; Field error must preserve login-err
  assert.equal(mergeDescribedBy('login-err', 'l-pass', false, true), 'login-err l-pass-error');
  // Clearing the Field error keeps login-err intact
  assert.equal(mergeDescribedBy('login-err l-pass-error', 'l-pass', false, false), 'login-err');
  // Hint + own + error combine cleanly without duplicating managed ids
  assert.equal(mergeDescribedBy('l-pass-hint login-err l-pass-error', 'l-pass', true, true), 'l-pass-hint login-err l-pass-error');
  assert.equal(mergeDescribedBy('l-pass-hint login-err', 'l-pass', false, false), 'login-err');
});
