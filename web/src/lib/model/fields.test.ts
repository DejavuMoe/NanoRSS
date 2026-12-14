import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createTouched } from './fields.ts';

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
