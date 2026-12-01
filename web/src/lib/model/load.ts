// What a page reads when it opens.

import { latest } from './async.ts';

export type Loaded<T> = { is: 'loading' } | { is: 'ready'; value: T } | { is: 'failed'; error: unknown };

/**
 * `state` is `loading` until the first answer. `load()` reads (again) and only the newest call writes its
 * answer. What is on screen stays there meanwhile: a failure keeps its place until the retry is answered (its
 * Retry button is what is busy), and a value is replaced only by a newer one.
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
  };
}
