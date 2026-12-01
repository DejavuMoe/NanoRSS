// The proxy form, and what saving it sends.

import type { Proxy, ProxyScheme } from '../api/types';

export interface ProxyForm {
  name: string;
  scheme: ProxyScheme;
  host: string;
  port: number | null;
  username: string;
  /** Never the stored password (it is write-only): empty when the form opens. */
  password: string;
}

/** The form of a stored proxy, or of a new one. */
export function proxyForm(p: Proxy | null): ProxyForm {
  return p
    ? { name: p.name, scheme: p.scheme, host: p.host, port: p.port, username: p.username ?? '', password: '' }
    : { name: '', scheme: 'socks5h', host: '', port: 1080, username: '', password: '' };
}

/**
 * The body of a save. The password has three answers and the API tells them apart: a new one replaces what is
 * stored, `null` removes it (`clearPassword`), and leaving it out keeps it. An empty box is "keep", so it is
 * left out; removing must be asked for.
 */
export function proxyBody(f: ProxyForm, clearPassword: boolean): Record<string, unknown> {
  const body: Record<string, unknown> = { name: f.name.trim(), scheme: f.scheme, host: f.host.trim(), port: f.port, username: f.username.trim() || null };
  if (clearPassword) body.password = null;
  else if (f.password) body.password = f.password;
  return body;
}
