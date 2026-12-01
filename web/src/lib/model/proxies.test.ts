import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Proxy } from '../api/types';
import { proxyBody, proxyForm } from './proxies.ts';

const stored: Proxy = {
  id: 3,
  name: 'Warp',
  scheme: 'socks5h',
  host: 'warpsocks',
  port: 1080,
  username: 'reader',
  has_password: true,
  feeds_using: 2,
  is_default: false,
  updated_at: 1_796_000_000,
};

test('the form of a stored proxy has its values and an empty password box', () => {
  assert.deepEqual(proxyForm(stored), { name: 'Warp', scheme: 'socks5h', host: 'warpsocks', port: 1080, username: 'reader', password: '' });
  assert.equal(proxyForm({ ...stored, username: null }).username, '');
  assert.deepEqual(proxyForm(null), { name: '', scheme: 'socks5h', host: '', port: 1080, username: '', password: '' });
});

test('an empty password box keeps the stored password: nothing about it is sent', () => {
  const sent = proxyBody(proxyForm(stored), false);
  assert.equal('password' in sent, false);
  assert.deepEqual(sent, { name: 'Warp', scheme: 'socks5h', host: 'warpsocks', port: 1080, username: 'reader' });
});

test('a typed password replaces the stored one', () => {
  assert.equal(proxyBody({ ...proxyForm(stored), password: 'new secret' }, false).password, 'new secret');
});

test('clearing the password sends null, which is not the same as sending nothing', () => {
  const sent = proxyBody(proxyForm(stored), true);
  assert.equal('password' in sent, true);
  assert.equal(sent.password, null);
});

test('names and hosts are sent without the spaces around them; an empty user name is no user name', () => {
  const sent = proxyBody({ ...proxyForm(stored), name: ' Warp ', host: ' warpsocks ', username: '  ' }, false);
  assert.equal(sent.name, 'Warp');
  assert.equal(sent.host, 'warpsocks');
  assert.equal(sent.username, null);
});
