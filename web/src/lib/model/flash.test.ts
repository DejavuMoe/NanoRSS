import assert from 'node:assert/strict';
import { test } from 'node:test';
import { flasher } from './flash.ts';

/** A clock the test turns by hand. */
function clock() {
  let now = 0;
  const timers: { at: number; fn: () => void }[] = [];
  return {
    after: (fn: () => void, ms: number) => {
      const t = { at: now + ms, fn };
      timers.push(t);
      return t;
    },
    cancel: (t: { at: number; fn: () => void }) => {
      const i = timers.indexOf(t);
      if (i >= 0) timers.splice(i, 1);
    },
    pending: () => timers.length,
    advance(ms: number) {
      now += ms;
      for (const t of timers.filter((x) => x.at <= now)) {
        timers.splice(timers.indexOf(t), 1);
        t.fn();
      }
    },
  };
}

test('a message is gone when its time is up', () => {
  const c = clock();
  const texts: Record<string, string> = {};
  const f = flasher(texts, c);
  f.say('bulk', 'Saved', 4000);
  assert.equal(texts.bulk, 'Saved');
  c.advance(3999);
  assert.equal(texts.bulk, 'Saved');
  c.advance(1);
  assert.equal('bulk' in texts, false);
});

test('the same words said twice are one message from the second saying: the first timer does not cut it short', () => {
  const c = clock();
  const texts: Record<string, string> = {};
  const f = flasher(texts, c);
  f.say('bulk', 'Saved', 4000);
  c.advance(3000);
  f.say('bulk', 'Saved', 4000);
  c.advance(1000); // the first timer fires here
  assert.equal(texts.bulk, 'Saved');
  c.advance(2999);
  assert.equal(texts.bulk, 'Saved');
  c.advance(1);
  assert.equal('bulk' in texts, false);
});

test('a newer message of another text replaces the older one, and the older timer leaves it alone', () => {
  const c = clock();
  const texts: Record<string, string> = {};
  const f = flasher(texts, c);
  f.say('f1', 'Saved', 4000);
  c.advance(1000);
  f.say('f1', 'Failed', 4000);
  c.advance(3000);
  assert.equal(texts.f1, 'Failed');
});

test('keys do not affect each other', () => {
  const c = clock();
  const texts: Record<string, string> = {};
  const f = flasher(texts, c);
  f.say('a', 'One', 1000);
  f.say('b', 'Two', 3000);
  c.advance(1000);
  assert.deepEqual(texts, { b: 'Two' });
});

test('signing out clears everything, and a timer started before does not touch what is said after', () => {
  const c = clock();
  const texts: Record<string, string> = {};
  const f = flasher(texts, c);
  f.say('bulk', 'Saved', 4000);
  f.clear();
  assert.deepEqual(texts, {});
  c.advance(1000);
  f.say('bulk', 'Saved', 4000);
  c.advance(3000); // the timer of the first one would fire here
  assert.equal(texts.bulk, 'Saved');
});

test('a message said again cancels its older timer, and clearing leaves no timer behind', () => {
  const c = clock();
  const texts: Record<string, string> = {};
  const f = flasher(texts, c);
  f.say('a', 'One', 4000);
  f.say('a', 'Two', 4000);
  f.say('b', 'Three', 4000);
  assert.equal(c.pending(), 2);
  f.clear();
  assert.equal(c.pending(), 0);
  assert.deepEqual(texts, {});
});

test("the page's own timers are called as plain functions, not as methods of another object", async (t) => {
  // a browser's setTimeout throws "Illegal invocation" when `this` is not the window (or undefined)
  const own = globalThis.setTimeout;
  const strict = function (this: unknown, ...args: Parameters<typeof setTimeout>) {
    if (this !== undefined && this !== globalThis) throw new TypeError('Illegal invocation');
    return own(...args);
  } as typeof setTimeout;
  globalThis.setTimeout = strict;
  t.after(() => {
    globalThis.setTimeout = own;
  });
  // a fresh copy of the module, which takes up the global timers as they are now
  const fresh = (await import(new URL('./flash.ts?strict-timers', import.meta.url).href)) as typeof import('./flash.ts');
  const texts: Record<string, string> = {};
  const f = fresh.flasher(texts);
  f.say('bulk', 'Paused 2 subscriptions', 4000);
  assert.equal(texts.bulk, 'Paused 2 subscriptions');
  f.clear();
});
