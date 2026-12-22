import assert from 'node:assert/strict';
import { test } from 'node:test';
import { learn, newPace, nextPart, scrolled, type Geometry, type Pace } from './ahead.ts';

const H = 800;
/** Parts of these heights, one after another, with the window's top at `top`. */
function geo(heights: number[], top = 0): Geometry {
  let y = -top;
  return { height: H, parts: heights.map((h) => ({ top: y, bottom: (y += h) })) };
}
const parts = (done: string) => [...done].map((c) => ({ translated: c === 'x', chars: c === 'x' ? 0 : 4000 }));
const still = newPace(0, 0);
const none = () => false;
const ask = (done: string, g: Geometry, pace: Pace = still, ms: number | null = null, lead: number | null = null, now = 0) =>
  nextPart(parts(done), g, pace, now, ms, lead, none);

test('what is on screen comes first, then the next part when it is near', () => {
  const heights = [1000, 3000, 3000, 3000];
  assert.deepEqual(ask('x...', geo(heights, 500)), { idx: 1, ahead: false });
  assert.deepEqual(ask('xx..', geo(heights, 500)), null, 'the third starts 2,700 px below the window');
  assert.deepEqual(ask('xx..', geo(heights, 2100)), { idx: 2, ahead: true }, 'less than a window and a half away');
  assert.deepEqual(ask('xxxx', geo(heights, 500)), null);
  // the part after the one just started with, wherever it is
  assert.deepEqual(ask('xx..', geo(heights, 500), still, null, 2), { idx: 2, ahead: true });
  // a failed part is passed over
  assert.deepEqual(nextPart(parts('x...'), geo(heights, 2100), still, 0, null, null, (i) => i === 1), { idx: 2, ahead: true });
});

test('a slow service is asked earlier, by the pace of the reading', () => {
  const heights = [1000, 6000, 6000];
  const g = geo(heights, 2600); // the third part starts 3,600 px below the window
  const pace: Pace = { speed: 0.06, up: false, downAt: 0, top: 2600, at: 0 }; // 60 px/s: there in a minute
  assert.equal(ask('xx.', g, pace, 5), null, '20 s for a part: later will do');
  assert.deepEqual(ask('xx.', g, pace, 11), { idx: 2, ahead: true }, '44 s: now');
  assert.equal(ask('xx.', g, pace, 11, null, 20_000), null, 'the reader has stopped');
  assert.equal(ask('xx.', g, { ...pace, speed: 0 }, 11), null);
});

test('never more than two parts beyond the window', () => {
  const heights = [900, 100, 100, 100, 100];
  assert.deepEqual(ask('xxx..', geo(heights)), null);
  assert.deepEqual(ask('xx...', geo(heights)), { idx: 2, ahead: true });
});

test('a part that was jumped over is translated only on the way back to it', () => {
  const heights = [1000, 3000, 3000, 1000];
  assert.equal(ask('x..x', geo(heights, 7050)), null);
  const up = { ...still, up: true };
  assert.deepEqual(ask('x..x', geo(heights, 7050), up), { idx: 2, ahead: true });
  assert.equal(ask('x.xx', geo(heights, 7050), up), null, 'three thousand px further up');
});

test('the pace: pauses count, jumps and long absences do not', () => {
  let p = newPace(0, 0);
  // 300 px every 5 s: 60 px/s
  for (let i = 1; i <= 40; i++) p = scrolled(p, i * 300, i * 5000, H);
  assert.ok(Math.abs(p.speed - 0.06) < 0.002, String(p.speed));
  const before = p.speed;
  p = scrolled(p, 30_000, 201_000, H);
  assert.deepEqual([p.speed, p.top, p.downAt], [before, 30_000, 200_000], 'a jump');
  p = scrolled(p, 30_300, 300_000, H);
  assert.equal(p.speed, before, 'back after a break');
  p = scrolled(p, 30_000, 301_000, H);
  assert.deepEqual([p.up, p.speed], [true, before]);
  // dragging the scrollbar: fast, but short
  let q = newPace(0, 0);
  for (let i = 1; i <= 10; i++) q = scrolled(q, i * 700, i * 16, H);
  assert.ok(q.speed < 0.01, String(q.speed));
});

test('the wait for a part is learnt from what the service took', () => {
  assert.equal(learn(null, 4000, 4000), 1);
  assert.equal(learn(1, 12_000, 4000), 2);
  assert.equal(learn(1, 500, 0), 1);
});
