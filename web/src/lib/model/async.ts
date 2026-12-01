// Two guards for async work. Pure: no runes, no DOM (see ./README.md).

/**
 * Wrap an action so that it runs one at a time: a call made while it is running joins that run instead of
 * starting another (a double press, a shortcut pressed while the button is busy).
 */
export function single<A extends unknown[], R>(fn: (...args: A) => Promise<R>): (...args: A) => Promise<R> {
  let running: Promise<R> | null = null;
  return (...args) => (running ??= fn(...args).finally(() => (running = null)));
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
