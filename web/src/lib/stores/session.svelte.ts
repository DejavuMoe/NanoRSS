import { api, setCsrfToken, setUnauthorizedHandler } from '../api/client';
import type { AuthState } from '../api/types';

class Session {
  loaded = $state(false);
  needsSetup = $state(false);
  authenticated = $state(false);
  username = $state<string | null>(null);
  https = $state(true);

  constructor() {
    setUnauthorizedHandler(() => this.apply({ needs_setup: false, authenticated: false, https: this.https }));
  }

  private apply(s: AuthState): void {
    this.needsSetup = s.needs_setup;
    this.authenticated = s.authenticated;
    this.username = s.username ?? null;
    this.https = s.https;
    setCsrfToken(s.csrf_token ?? null);
    this.loaded = true;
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

  async logout(): Promise<void> {
    try {
      await api<void>('POST', '/auth/logout');
    } finally {
      this.apply({ needs_setup: false, authenticated: false, https: this.https });
    }
  }
}

export const session = new Session();
