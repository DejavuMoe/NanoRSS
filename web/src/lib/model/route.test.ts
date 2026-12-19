import assert from 'node:assert/strict';
import { test } from 'node:test';
import { linkAction, match, positiveId, settingsRoute } from './route.ts';

test('a pattern matches its path and decodes the parameters', () => {
  assert.deepEqual(match('/feed/:id', '/feed/12'), { id: '12' });
  assert.deepEqual(match('/folder/:id', '/folder/a%20b'), { id: 'a b' });
  assert.equal(match('/feed/:id', '/folder/12'), null);
  assert.equal(match('/feed/:id', '/feed/12/x'), null);
});

test('a path that is not valid percent-encoding does not match instead of throwing', () => {
  assert.equal(match('/feed/:id', '/feed/%E0%A4%A'), null);
  assert.equal(match('/feed/:id', '/feed/%'), null);
});

test('only a positive whole number is an id', () => {
  assert.equal(positiveId('12'), 12);
  for (const bad of ['abc', '0', '-1', '1e3', '1.5', '', ' 1', null, undefined, '99999999999999999999']) assert.equal(positiveId(bad), null, String(bad));
});

test('a link to the page that is open does nothing; a link to an anchor of it is left to the browser', () => {
  const at = { pathname: '/settings/feeds', search: '?edit=1', hash: '' };
  assert.equal(linkAction({ pathname: '/settings/feeds', search: '?edit=1', hash: '' }, at), 'none');
  assert.equal(linkAction({ pathname: '/settings/feeds', search: '?edit=1', hash: '#main' }, at), 'browser');
  assert.equal(linkAction({ pathname: '/settings/feeds', search: '?edit=1', hash: '#main' }, { ...at, hash: '#main' }), 'none');
  assert.equal(linkAction({ pathname: '/settings/feeds', search: '', hash: '' }, at), 'navigate');
  assert.equal(linkAction({ pathname: '/unread', search: '?edit=1', hash: '#x' }, at), 'navigate');
});

test('F-17: settingsRoute matches /settings and /settings/:slug strictly, rejecting extra segments', () => {
  const slugs = ['feeds', 'folders', 'general', 'public'];
  assert.deepEqual(settingsRoute('/settings', slugs), { is: 'index' });
  assert.deepEqual(settingsRoute('/settings/feeds', slugs), { is: 'section', slug: 'feeds' });
  assert.deepEqual(settingsRoute('/settings/unknown', slugs), { is: 'invalid' });
  assert.deepEqual(settingsRoute('/settings/feeds/extra', slugs), { is: 'invalid' });
  assert.deepEqual(settingsRoute('/settings/feeds/a/b', slugs), { is: 'invalid' });
});
