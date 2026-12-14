// A zone with daylight saving time, set before any date is made (each test file runs in a process of its own).
process.env.TZ = 'America/New_York';

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { dayOf } from './dates.ts';

const at = (y: number, m: number, d: number, h: number, min = 0): number => new Date(y, m - 1, d, h, min).getTime() / 1000;

test('today and yesterday are calendar days', () => {
  const now = at(2026, 6, 10, 9);
  assert.equal(dayOf(at(2026, 6, 10, 0, 5), now), 'today');
  assert.equal(dayOf(at(2026, 6, 9, 23, 59), now), 'yesterday');
  assert.equal(dayOf(at(2026, 6, 8, 23, 59), now), null);
});

test('just after midnight following the 23-hour day, that day is still yesterday', () => {
  // 2026-03-08 has 23 hours in New York: 24 hours before 00:30 on the 9th is the 7th
  const now = at(2026, 3, 9, 0, 30);
  assert.equal(dayOf(at(2026, 3, 8, 12), now), 'yesterday');
  assert.equal(dayOf(at(2026, 3, 7, 23, 45), now), null);
});

test('late on the day after the 25-hour day, yesterday is the day before', () => {
  // 2026-11-01 has 25 hours in New York
  const now = at(2026, 11, 2, 23, 30);
  assert.equal(dayOf(at(2026, 11, 1, 23, 50), now), 'yesterday');
  assert.equal(dayOf(at(2026, 11, 2, 0, 10), now), 'today');
});
