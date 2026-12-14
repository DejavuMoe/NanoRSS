// Thin fetch wrapper for /api/v1 (docs/design.md §9): CSRF header, JSON
// errors, and a hook for expired sessions. Types live in ./types.ts.

export let sessionEpoch = 0;
let csrfToken: string | null = null;
let onUnauthorized: (() => void) | null = null;

export function setCsrfToken(token: string | null): void {
  csrfToken = token;
  sessionEpoch++;
}

/** Called when a request fails with 401 (session expired or revoked). */
export function setUnauthorizedHandler(fn: () => void): void {
  onUnauthorized = fn;
}

export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly retryAfter: number | null;

  constructor(status: number, code: string, message: string, retryAfter: number | null = null) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
    this.retryAfter = retryAfter;
  }
}

type Method = 'GET' | 'POST' | 'PATCH' | 'PUT' | 'DELETE';

/** The requests whose 401 is an answer about the request, not about the session. */
const SIGN_IN_OUT = new Set(['/auth/login', '/auth/logout']);

async function request<T>(method: Method, path: string, body?: BodyInit, contentType?: string): Promise<T> {
  const epoch = sessionEpoch;
  const headers: Record<string, string> = { Accept: 'application/json' };
  if (contentType) headers['Content-Type'] = contentType;
  if (method !== 'GET' && csrfToken) headers['X-CSRF-Token'] = csrfToken;

  let res: Response;
  try {
    res = await fetch(`/api/v1${path}`, { method, headers, credentials: 'same-origin', body });
  } catch {
    throw new ApiError(0, 'network', 'network');
  }

  if (!res.ok) {
    let code = 'http_error';
    let message = res.statusText || `HTTP ${res.status}`;
    try {
      const data = (await res.json()) as { error?: { code?: string; message?: string } };
      code = data.error?.code ?? code;
      message = data.error?.message ?? message;
    } catch {
      // non-JSON error body
    }
    // A 401 means the session is gone, wherever it was asked for (changing the password included). Signing in
    // and out answer 401 for their own reasons: a wrong password, or no session to end.
    if (res.status === 401 && epoch === sessionEpoch && !SIGN_IN_OUT.has(path)) onUnauthorized?.();
    const retry = Number(res.headers.get('Retry-After'));
    throw new ApiError(res.status, code, message, Number.isFinite(retry) && retry > 0 ? retry : null);
  }
  return res.status === 204 ? (undefined as T) : ((await res.json()) as T);
}

export function api<T>(method: Method, path: string, body?: unknown): Promise<T> {
  return body === undefined
    ? request<T>(method, path)
    : request<T>(method, path, JSON.stringify(body), 'application/json');
}

/**
 * POST a file as it is (OPML import). Its bytes are sent unread: the server decides what encoding they are in, and
 * refuses what is not UTF-8 instead of receiving it already mangled into replacement characters.
 */
export function apiRaw<T>(path: string, body: Blob, contentType: string): Promise<T> {
  return request<T>('POST', path, body, contentType);
}
