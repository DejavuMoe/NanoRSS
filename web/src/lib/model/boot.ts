// What the app shows before (and instead of) the reader: one phase, decided in one place. Pure (see ./purity.test.ts).

/** unknown: /auth/state has not answered. setup: no user exists yet. out / in: signed out / signed in. */
export type SessionIs = 'unknown' | 'setup' | 'out' | 'in';

/**
 * The data every signed-in view needs (feeds, folders, counters, settings, proxies): being read, or answered.
 * A part that could not be read does not stop the app: the views that need it say so in their own place
 * (`createShared` in ./load.ts).
 */
export type SharedIs = 'loading' | 'ready';

export type Phase = 'starting' | 'failed' | 'setup' | 'signed-out' | 'loading' | 'ready';

/** `bootFailed`: the session state could not be read at all. Only that stops the whole app. */
export function phase(session: SessionIs, bootFailed: boolean, shared: SharedIs): Phase {
  switch (session) {
    case 'unknown':
      return bootFailed ? 'failed' : 'starting';
    case 'setup':
      return 'setup';
    case 'out':
      return 'signed-out';
    case 'in':
      return shared;
  }
}
