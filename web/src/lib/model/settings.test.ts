import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Settings } from '../api/types';
import { mergeSettings, settingsForm, settingsPatch, translateForm, translatePatch } from './settings.ts';

const stored: Settings = {
  default_interval: 3600,
  default_proxy_id: 4,
  retain_read_days: 30,
  retain_unread_days: 180,
  tombstone_days: 30,
  keyboard_shortcuts: true,
  mark_read_on_open: true,
  page_size: 50,
  fetch_favicons: true,
  user_agent: null,
  zh_convert: 'off',
  translate_provider: 'azure',
  translate_target: 'zh-Hans',
  translate_region: null,
  translate_titles: true,
  translate_max_chars: 20000,
  translate_openai_base: 'https://api.openai.com/v1',
  translate_openai_model: '',
  translate_anthropic_base: 'https://api.anthropic.com',
  translate_anthropic_model: '',
  default_user_agent: 'NanoRSS/0.1',
};

test('the form shows minutes, the proxy as a choice and an unset User-Agent as empty', () => {
  const f = settingsForm(stored);
  assert.equal(f.default_interval, 60);
  assert.equal(f.proxy, '4');
  assert.equal(f.user_agent, '');
  assert.equal(settingsForm({ ...stored, default_proxy_id: null }).proxy, '');
  assert.equal('default_user_agent' in f, false);
});

test('discarding a change: the form of what the server has is the same every time it is made', () => {
  // "Discard" on the General page used to convert the form a second time: 60 minutes became 1, and the page
  // stayed unsaved. The form is always made from the stored settings, never from a form.
  const shown = settingsForm(stored);
  const edited = { ...shown, page_size: 20 };
  assert.notDeepEqual(edited, shown);
  assert.deepEqual(settingsForm(stored), shown);
  // @ts-expect-error a form is not Settings: converting it again must not compile
  settingsForm(shown);
});

test('saving sends seconds, the proxy id and null for an empty User-Agent; never the default User-Agent', () => {
  const sent = settingsPatch({ ...settingsForm(stored), default_interval: 15, proxy: '', user_agent: '  Reader/1.0 ' });
  assert.equal(sent.default_interval, 900);
  assert.equal(sent.default_proxy_id, null);
  assert.equal(sent.user_agent, 'Reader/1.0');
  assert.equal('default_user_agent' in sent, false);
  assert.equal('proxy' in sent, false);
  // unchanged settings go back as they came
  const same = Object.fromEntries(Object.entries(stored).filter(([k]) => k !== 'default_user_agent' && !k.startsWith('translate_')));
  assert.deepEqual(settingsPatch(settingsForm(stored)), same);
});

test('F-10: mergeSettings keeps edits made while a save was in flight instead of clobbering them', () => {
  const base = settingsForm(stored);
  const sent = { ...base, page_size: 30, user_agent: '  Custom/1.0 ' };
  const saved = settingsForm({ ...stored, page_size: 30, user_agent: 'Custom/1.0' });
  // No concurrent edit: saved server-trimmed values win cleanly
  assert.deepEqual(mergeSettings(sent, sent, saved), saved);
  // User edited retain_read_days while save was in flight: preserved while saved fields take server values
  const concurrent = { ...sent, retain_read_days: 90 };
  const merged = mergeSettings(concurrent, sent, saved);
  assert.equal(merged.retain_read_days, 90);
  assert.equal(merged.page_size, 30);
  assert.equal(merged.user_agent, 'Custom/1.0');
});

test('translation has a page of its own: the General form neither shows nor sends it', () => {
  const f = settingsForm(stored);
  assert.equal('translate_provider' in f, false);
  assert.equal('translate_target' in settingsPatch(f), false);
});

test('the Translation form shows a global Azure resource as an empty region, and sends it back as null', () => {
  const f = translateForm(stored);
  assert.equal(f.translate_region, '');
  assert.deepEqual(translatePatch(f), {
    translate_provider: 'azure',
    translate_target: 'zh-Hans',
    translate_region: null,
    translate_titles: true,
    translate_max_chars: 20000,
    translate_openai_base: 'https://api.openai.com/v1',
    translate_openai_model: '',
    translate_anthropic_base: 'https://api.anthropic.com',
    translate_anthropic_model: '',
  });
  assert.equal(translatePatch({ ...f, translate_region: ' eastasia ' }).translate_region, 'eastasia');
  assert.equal(translatePatch({ ...f, translate_openai_model: ' gpt-x ' }).translate_openai_model, 'gpt-x');
});
