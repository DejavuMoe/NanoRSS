// Helpers for the model tests (never imported by the app).

/** A promise settled by hand, to decide the order in which answers arrive. */
export function deferred<T>(): { promise: Promise<T>; resolve: (v: T) => void; reject: (e: unknown) => void } {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

/** Let everything that is ready to run, run. */
export const tick = (): Promise<void> => new Promise((r) => setImmediate(r));
