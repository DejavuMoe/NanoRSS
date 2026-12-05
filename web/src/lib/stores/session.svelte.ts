import { api, ApiError, sessionEpoch, setCsrfToken, setUnauthorizedHandler } from '../api/client';
import type { AuthState } from '../api/types';
import { single } from '../model/async.ts';
import type { SessionIs } from '../model/boot.ts';
import { data } from './data.svelte';
import { entries } from './entries.svelte';

class Session {
  is = $state<SessionIs>('unknown');
  username = $state<string | null>(null);

  constructor() {
    // a 401 on any request: the session expired or was revoked
    setUnauthorizedHandler(() => this.apply({ authenticated: false }));
  }

  private apply(s: Partial<AuthState>): void {
    this.is = s.needs_setup ? 'setup' : s.authenticated ? 'in' : 'out';
    if (this.is !== 'in') {
      data.reset();
      entries.reset();
    }
    this.username = s.username ?? null;
    setCsrfToken(s.csrf_token ?? null);
  }

  async load(): Promise<void> {
    this.apply(await api<AuthState>('GET', '/auth/state'));
  }

  async login(username: string, password: string): Promise<void> {
    this.apply(await api<AuthState>('POST', '/auth/login', { username, password }));
  }

  async setup(setupToken: string, username: string, password: string): Promise<void> {
    this.apply(await api<AuthState>('POST', '/auth/setup', { setup_token: setupToken, username, password }));
  }

  async changePassword(current: string, next: string): Promise<void> {
    await api<void>('POST', '/auth/password', { current, new: next });
  }

  /** Signed out here only once the server has ended the session (or says there is none); a failure is thrown. */
  logout = single(async (): Promise<void> => {
    const epoch = sessionEpoch;
    try {
      await api<void>('POST', '/auth/logout');
    } catch (e) {
      if (!(e instanceof ApiError && e.status === 401)) throw e;
    }
    if (epoch === sessionEpoch) this.apply({ authenticated: false });
  });
}

export const session = new Session();
