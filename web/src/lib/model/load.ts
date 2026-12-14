// What a page reads when it opens.

import { latest } from './async.ts';

export type Loaded<T> = { is: 'loading' } | { is: 'ready'; value: T } | { is: 'failed'; error: unknown };

/**
 * `state` is `loading` until the first answer. `load()` reads (again) and only the newest call writes its
 * answer. What is on screen stays there meanwhile: a failure keeps its place until the retry is answered (its
 * Retry button is what is busy), and a value is replaced only by a newer one. `set()` is a value the page learnt
 * from an answer of its own (a save): it wins over any read still on its way.
 */
export function createLoad<T>(read: () => Promise<T>) {
  const calls = latest();
  return {
    state: { is: 'loading' } as Loaded<T>,
    async load(): Promise<void> {
      const current = calls.begin();
      try {
        const value = await read();
        if (current()) this.state = { is: 'ready', value };
      } catch (error) {
        if (current()) this.state = { is: 'failed', error };
      }
    },
    set(value: T): void {
      calls.cancel();
      this.state = { is: 'ready', value };
    },
  };
}

/**
 * Data that several views share, read in named parts (feeds, folders, settings…). A part that has never been read
 * is failed with its error, so each view that needs it can say so in its own place while the other views keep
 * working. Once a part has been read, a later reload that fails leaves it as it was: what is on screen is the last
 * answer, not an error. Each part is read by several callers (a refresh, the fetch watcher, a dialog): only the
 * newest read of a part writes its answer, and an older one, answer or failure, changes nothing at all.
 */
export function createShared<K extends string>() {
  let read = new Set<K>();
  const reads = new Map<K, ReturnType<typeof latest>>();
  return {
    failed: {} as Partial<Record<K, unknown>>,
    /** Read one part; a failure is recorded (if the part was never read) and thrown. A stale answer is dropped. */
    async run<T>(part: K, load: () => Promise<T>, apply?: (value: T) => void): Promise<void> {
      const owner = read;
      let calls = reads.get(part);
      if (!calls) reads.set(part, (calls = latest()));
      const current = calls.begin();
      try {
        const value = await load();
        if (owner !== read || !current()) return;
        apply?.(value);
        read.add(part);
        delete this.failed[part];
      } catch (error) {
        if (owner !== read || !current()) return;
        if (!read.has(part)) this.failed[part] = error;
        throw error;
      }
    },
    /** The error of the first of `parts` that could not be read, or null when all of them are there. */
    failure(parts: readonly K[]): unknown {
      for (const p of parts) if (p in this.failed) return this.failed[p];
      return null;
    },
    /** Signed out: nothing read for the last session counts for the next one. */
    reset(): void {
      read = new Set<K>();
      this.failed = {};
    },
  };
}
