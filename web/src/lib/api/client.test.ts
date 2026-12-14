import assert from 'node:assert/strict';
import { test } from 'node:test';
import { api, apiRaw, ApiError, setCsrfToken, setUnauthorizedHandler } from './client.ts';

const unauthorized = (): Response => new Response(JSON.stringify({ error: { code: 'unauthenticated', message: 'login required' } }), { status: 401 });

function signedIn(t: { after: (fn: () => void) => void }): { signedOut: () => number } {
  let n = 0;
  setCsrfToken('token');
  setUnauthorizedHandler(() => n++);
  t.after(() => {
    setUnauthorizedHandler(() => {});
    setCsrfToken(null);
  });
  return { signedOut: () => n };
}

test('a 401 while changing the password signs out: the session is gone', async (t) => {
  t.mock.method(globalThis, 'fetch', async () => unauthorized());
  const s = signedIn(t);
  await assert.rejects(api('POST', '/auth/password', { current: 'a', new: 'b' }), (e: unknown) => e instanceof ApiError && e.code === 'unauthenticated');
  assert.equal(s.signedOut(), 1);
});

test('a 401 from signing in or out is an answer about that request, not a lost session', async (t) => {
  t.mock.method(globalThis, 'fetch', async () => new Response(JSON.stringify({ error: { code: 'invalid_credentials', message: 'wrong' } }), { status: 401 }));
  const s = signedIn(t);
  await assert.rejects(api('POST', '/auth/login', { username: 'a', password: 'b' }), ApiError);
  await assert.rejects(api('POST', '/auth/logout'), ApiError);
  assert.equal(s.signedOut(), 0);
});

test('a file is sent as its own bytes, never read as text first', async (t) => {
  const seen: { body: unknown; type: string | undefined }[] = [];
  t.mock.method(globalThis, 'fetch', async (_url: string, init: RequestInit) => {
    seen.push({ body: init.body, type: (init.headers as Record<string, string>)['Content-Type'] });
    return new Response(JSON.stringify({ imported: 0, existing: 0, failed: [] }), { status: 200 });
  });
  signedIn(t);
  // Latin-1 bytes that are not UTF-8: reading them as text would turn them into U+FFFD
  const file = new Blob([new Uint8Array([0x3c, 0x6f, 0xe9, 0x3e])]);
  await apiRaw('/opml/import', file, 'text/x-opml');
  assert.equal(seen[0]?.body, file);
  assert.equal(seen[0]?.type, 'text/x-opml');
});
