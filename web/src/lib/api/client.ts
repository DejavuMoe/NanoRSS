// Thin fetch wrapper for /api/v1 (docs/design.md §9): CSRF header, JSON
// errors, and a hook for expired sessions. Types live in ./types.ts.

let csrfToken: string | null = null;
let onUnauthorized: (() => void) | null = null;

export function setCsrfToken(token: string | null): void {
  csrfToken = token;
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

async function request<T>(method: Method, path: string, body?: BodyInit, contentType?: string): Promise<T> {
  const headers: Record<string, string> = { Accept: 'application/json' };
  if (contentType) headers['Content-Type'] = contentType;
  if (method !== 'GET' && csrfToken) headers['X-CSRF-Token'] = csrfToken;

  let res: Response;
  try {
    res = await fetch(`/api/v1${path}`, { method, headers, credentials: 'same-origin', body });
  } catch {
    throw new ApiError(0, 'network', '无法连接服务器');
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
    if (res.status === 401 && !path.startsWith('/auth/')) onUnauthorized?.();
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

/** POST a raw text body (OPML import). */
export function apiText<T>(path: string, text: string, contentType: string): Promise<T> {
  return request<T>('POST', path, text, contentType);
}

export function errorMessage(e: unknown): string {
  if (e instanceof ApiError) return e.message;
  return e instanceof Error ? e.message : String(e);
}
