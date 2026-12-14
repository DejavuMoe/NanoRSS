// Two guards for async work. Pure: no runes, no DOM (see ./purity.test.ts).

/**
 * Wrap an action so that it runs one at a time: a call made while it is running joins that run instead of
 * starting another (a double press, a shortcut pressed while the button is busy).
 */
export function single<A extends unknown[], R>(fn: (...args: A) => Promise<R>): (...args: A) => Promise<R> {
  let running: Promise<R> | null = null;
  return (...args) => (running ??= fn(...args).finally(() => (running = null)));
}

/**
 * Save the newest value, one request at a time. A value handed over while a save is running waits its turn and
 * is never sent if a newer one arrives first. `save` is told whether its value is still the last one handed
 * over (only then may it write the server's answer over what is on screen). A failed save drops what was
 * waiting and calls `failed`, which puts back what the server has. The promise settles when nothing is left.
 */
export function newest<T>(
  save: (value: T, last: () => boolean) => Promise<unknown>,
  failed: (error: unknown) => unknown,
): (value: T) => Promise<void> {
  let next: [T] | null = null;
  let running: Promise<void> | null = null;
  const drain = async (): Promise<void> => {
    try {
      for (let one = next; one; one = next) {
        next = null;
        try {
          await save(one[0], () => !next);
        } catch (e) {
          next = null;
          await failed(e);
        }
      }
    } finally {
      running = null;
    }
  };
  return (value) => {
    next = [value];
    return (running ??= drain());
  };
}

/**
 * A value the user changes faster than it can be saved (an order, say). A change is on screen at once and saved
 * with `newest()`. The server's answer is written back only when nothing newer is on screen; when a save fails,
 * what the server last confirmed is put back and `failed` is told, once.
 */
export function optimistic<T>(io: {
  /** what is on screen */
  read: () => T;
  write: (value: T) => void;
  /** resolves with what the server has now */
  save: (value: T) => Promise<T>;
  failed: (error: unknown) => unknown;
}): (value: T) => Promise<void> {
  // what the server last confirmed, kept while something on screen is unsaved
  let base: [T] | null = null;
  const send = newest<T>(
    async (value, last) => {
      const got = await io.save(value);
      if (last()) io.write(got);
      base = last() ? null : [got];
    },
    (e) => {
      if (base) io.write(base[0]);
      base = null;
      return io.failed(e);
    },
  );
  return (value) => {
    base ??= [io.read()];
    io.write(value);
    return send(value);
  };
}

/**
 * Only the latest request may write its answer. `begin()` starts a request and returns `isCurrent`, which turns
 * false as soon as another one begins or `cancel()` is called (a local change made the pending answer stale).
 */
export function latest(): { begin: () => () => boolean; cancel: () => void } {
  let n = 0;
  return {
    begin() {
      const mine = ++n;
      return () => mine === n;
    },
    cancel() {
      n++;
    },
  };
}
