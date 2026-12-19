// Following the fetches the server runs on its own time. Pure: no runes, no DOM.

/** idle: nothing followed; watching: following queued fetches; again: asked to follow again meanwhile. */
export type WatchIs = 'idle' | 'watching' | 'again';

export interface WatchIO {
  sleep: (ms: number) => Promise<void>;
  status: () => Promise<{ fetching: number; queued: number }>;
  /** Read the subscriptions again, so each fetched feed turns to its result. */
  reload: () => Promise<void>;
  /** Nothing is queued any more (or the time is up): read what depends on the results (the counters). */
  done: () => Promise<void>;
  now: () => number;
  /** The session; a watch that started in another one stops without touching anything. */
  session: () => number;
}

/**
 * `start()` follows queued fetches (refresh all, a resumed feed, a new route, an import): the subscriptions are
 * read again every `every` ms until the server has nothing queued, for at most `max` ms after the last request. A
 * request made while a round is on its way (`again`) is looked at after that round, never lost: the round's
 * status may be older than the fetch that was just asked for.
 */
export function createWatch(io: WatchIO, every: number, max: number) {
  let until = 0;
  return {
    is: 'idle' as WatchIs,
    start(): void {
      if (this.is !== 'idle') {
        until = Math.max(until, io.now() + max);
        this.is = 'again';
        return;
      }
      this.is = 'watching';
      void this.run();
    },
    async run(): Promise<void> {
      const session = io.session();
      const alive = (): boolean => session === io.session();
      until = io.now() + max;
      try {
        for (;;) {
          await io.sleep(every);
          if (!alive()) return;
          this.is = 'watching';
          const st = await io.status();
          if (!alive()) return;
          await io.reload();
          if (!alive()) return;
          // asked again while this round was on its way: its status may predate that request
          if ((this.is as WatchIs) === 'again') continue;
          if (st.fetching + st.queued === 0 || io.now() >= until) break;
        }
        await io.done();
      } catch {
        // signed out or offline: the next reload catches up
      } finally {
        if (alive()) {
          // asked again while the counters were read (or after the last round): that request gets a watch of its own
          const again = (this.is as WatchIs) === 'again';
          this.is = 'idle';
          if (again) this.start();
        }
      }
    },
    /** Signed out: whatever was followed belongs to the old session. */
    reset(): void {
      this.is = 'idle';
      until = 0;
    },
  };
}
