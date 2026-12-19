import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createWatch, type WatchIO } from './watch.ts';
import { deferred, tick } from './testing.ts';

/** A watch whose waits, status answers and reloads are settled by hand. */
function harness(whileDone?: () => void) {
  const sleeps: (() => void)[] = [];
  const statuses: ReturnType<typeof deferred<{ fetching: number; queued: number }>>[] = [];
  const reloads: ReturnType<typeof deferred<void>>[] = [];
  let session = 1;
  let clock = 0;
  let done = 0;
  const io: WatchIO = {
    sleep: () => new Promise<void>((r) => sleeps.push(r)),
    status: () => {
      const d = deferred<{ fetching: number; queued: number }>();
      statuses.push(d);
      return d.promise;
    },
    reload: () => {
      const d = deferred<void>();
      reloads.push(d);
      return d.promise;
    },
    done: async () => {
      done++;
      whileDone?.();
    },
    now: () => clock,
    session: () => session,
  };
  const watch = createWatch(io, 2500, 180_000);
  /** One round: the wait ends, the server says `queued`, the subscriptions are read. */
  const round = async (queued: number, between?: () => void): Promise<void> => {
    await tick();
    sleeps.shift()?.();
    await tick();
    statuses.shift()?.resolve({ fetching: 0, queued });
    await tick();
    between?.();
    reloads.shift()?.resolve();
    await tick();
  };
  return {
    watch,
    round,
    sleeps,
    statuses,
    reloads,
    done: () => done,
    signOut: () => session++,
    later: (ms: number) => (clock += ms),
  };
}

test('the watch reads the subscriptions until nothing is queued, then the counters, then stops', async () => {
  const h = harness();
  h.watch.start();
  assert.equal(h.watch.is, 'watching');
  await h.round(2);
  assert.equal(h.watch.is, 'watching');
  await h.round(0);
  await tick();
  assert.equal(h.done(), 1);
  assert.equal(h.watch.is, 'idle');
});

test('a fetch asked for while a round is on its way is followed, not lost to that round\'s older status', async () => {
  const h = harness();
  h.watch.start();
  // the status says nothing is queued, but a refresh is asked for while the subscriptions are read
  await h.round(0, () => h.watch.start());
  assert.equal(h.watch.is, 'again');
  assert.equal(h.done(), 0);
  // the next round looks again
  assert.equal(h.sleeps.length, 1);
  await h.round(0);
  await tick();
  assert.equal(h.done(), 1);
  assert.equal(h.watch.is, 'idle');
});

test('asking again while the watch waits keeps one watch running', async () => {
  const h = harness();
  h.watch.start();
  h.watch.start();
  assert.equal(h.watch.is, 'again');
  await tick();
  assert.equal(h.sleeps.length, 1);
  await h.round(0);
  await tick();
  assert.equal(h.watch.is, 'idle');
  assert.equal(h.done(), 1);
});

test('the watch gives up after its time is up, even while fetches stay queued', async () => {
  const h = harness();
  h.watch.start();
  await h.round(3);
  h.later(180_000);
  await h.round(3);
  await tick();
  assert.equal(h.watch.is, 'idle');
  assert.equal(h.done(), 1);
});

test('a watch of a session that ended touches nothing of the next one', async () => {
  const h = harness();
  h.watch.start();
  h.signOut();
  h.watch.reset();
  // the next session starts its own watch
  h.watch.start();
  assert.equal(h.watch.is, 'watching');
  await tick();
  // the old watch's wait ends: it stops without a status request and leaves the new one as it is
  h.sleeps.shift()?.();
  await tick();
  assert.equal(h.watch.is, 'watching');
  assert.equal(h.done(), 0);
});

test('a fetch asked for while the counters are read starts a watch of its own', async () => {
  let again: (() => void) | undefined;
  const h = harness(() => again?.());
  again = () => {
    again = undefined;
    h.watch.start();
  };
  h.watch.start();
  await h.round(0);
  await tick();
  assert.equal(h.done(), 1);
  // the request made while the counters were read is not lost to the `idle` the first watch ends in
  assert.equal(h.watch.is, 'watching');
  await h.round(0);
  await tick();
  assert.equal(h.done(), 2);
  assert.equal(h.watch.is, 'idle');
});

test('F-14: start() called during sleep() extends the deadline instead of stopping on timeout', async () => {
  const h = harness();
  h.watch.start();
  await h.round(2);
  // Advance almost to the 180s cap while waiting in sleep()
  h.later(179_000);
  h.watch.start();
  // Sleep finishes at 180s; the deadline must have been extended from 179s
  h.later(1_000);
  await h.round(2);
  assert.equal(h.watch.is, 'watching');
  assert.equal(h.done(), 0);
  // A delayed wakeup does not shift the cap past 180 seconds from the last request.
  h.later(179_000);
  await h.round(2);
  await tick();
  assert.equal(h.done(), 1);
  assert.equal(h.watch.is, 'idle');
});

test('F-14: an error in status() recovers back to idle, or restarts if asked again meanwhile', async () => {
  const h = harness();
  h.watch.start();
  await tick();
  h.sleeps.shift()?.();
  await tick();
  h.statuses.shift()?.reject(new Error('offline'));
  await tick();
  assert.equal(h.watch.is, 'idle');
  assert.equal(h.done(), 0);

  // Can start again cleanly after a failure
  h.watch.start();
  assert.equal(h.watch.is, 'watching');
  await tick();
  h.sleeps.shift()?.();
  await tick();
  // Asked again while status() is in flight and about to fail -> restarts a new watch
  h.watch.start();
  h.statuses.shift()?.reject(new Error('blip'));
  await tick();
  assert.equal(h.watch.is, 'watching');
  await h.round(0);
  await tick();
  assert.equal(h.done(), 1);
  assert.equal(h.watch.is, 'idle');
});
