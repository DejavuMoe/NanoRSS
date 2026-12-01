// What the app shows before (and instead of) the reader: one phase, decided in one place. Pure (see ./README.md).

/** unknown: /auth/state has not answered. setup: no user exists yet. out / in: signed out / signed in. */
export type SessionIs = 'unknown' | 'setup' | 'out' | 'in';

/** The data every signed-in view needs (feeds, folders, counters, settings, proxies). */
export type SharedIs = 'loading' | 'ready' | 'failed';

export type Phase = 'starting' | 'failed' | 'setup' | 'signed-out' | 'loading' | 'ready';

/**
 * `bootFailed`: the session state could not be read at all. A failure to load the shared data only counts while
 * signed in: when the session ended meanwhile (a 401 on one of those requests), signing in is what comes next.
 */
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
