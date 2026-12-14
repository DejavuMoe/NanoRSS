import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createLangSwitch, type Catalog } from './lang.ts';
import { deferred } from './testing.ts';

test('English switches once its catalog is there; Chinese needs none', async () => {
  let loads = 0;
  const lang = createLangSwitch(async () => {
    loads++;
    return { 你好: 'Hello' };
  });
  assert.equal(await lang.choose('zh-CN'), 'zh-CN');
  assert.equal(loads, 0);
  assert.equal(await lang.choose('en'), 'en');
  assert.deepEqual(lang.catalog, { 你好: 'Hello' });
  // read once
  assert.equal(await lang.choose('en'), 'en');
  assert.equal(loads, 1);
});

test('a catalog that cannot be read changes nothing, and English can be asked for again', async () => {
  let fail = true;
  const lang = createLangSwitch(async () => {
    if (fail) throw new Error('offline');
    return { 你好: 'Hello' };
  });
  assert.equal(await lang.choose('en'), null);
  assert.equal(lang.catalog, null);
  fail = false;
  assert.equal(await lang.choose('en'), 'en');
});

test('a choice made while the catalog is on its way wins', async () => {
  const d = deferred<Catalog>();
  const lang = createLangSwitch(() => d.promise);
  const en = lang.choose('en');
  assert.equal(await lang.choose('zh-CN'), 'zh-CN');
  d.resolve({ 你好: 'Hello' });
  assert.equal(await en, null);
  // the catalog that arrived is kept for the next time
  assert.equal(await lang.choose('en'), 'en');
});
