// Dropdown options shared by the add dialog and the feed editor.

import { tr } from './i18n.svelte';
import { data } from './stores/data.svelte';

// what the options stand for when a form is sent
export { folderId, network } from './model/feeds.ts';

/** [value, label, lang?] */
export type Opt = [value: string, label: string, lang?: string];

export const folderOptions = (): Opt[] => [['', tr('未分类')], ...data.folders.map((f): Opt => [String(f.id), f.name])];

/** The Chinese conversions, `off` first (the General page's choices). */
export const zhOptions = (): Opt[] => [
  ['off', tr('不转换')],
  ['s2t', tr('简体 → 繁体')],
  ['s2tw', tr('简体 → 繁体（台湾）')],
  ['s2twp', tr('简体 → 繁体（台湾，含惯用词）')],
  ['s2hk', tr('简体 → 繁体（香港）')],
  ['t2s', tr('繁体 → 简体')],
  ['tw2sp', tr('繁体（台湾）→ 简体（含惯用词）')],
];

/** A public page's choices: none, the reader's own ('follow', named with the General page's choice), or one for all. */
export function publicZhOptions(): Opt[] {
  const all = zhOptions();
  const def = all.find(([value]) => value === (data.settings?.zh_convert ?? 'off'));
  return [all[0] as Opt, ['follow', tr('跟随阅读器设置（{name}）', { name: def ? def[1] : tr('不转换') })], ...all.slice(1)];
}

/** The translation services, named in the interface language where they have no name of their own. */
export const serviceName = (p: string): string =>
  p === 'openai' ? tr('OpenAI 兼容接口') : p === 'anthropic' ? tr('Anthropic 接口') : (SERVICE[p] ?? p);

/** A feed's choices: follow the General page ('', named with what it is now), or one of its own. */
export function feedZhOptions(): Opt[] {
  const all = zhOptions();
  const def = all.find(([value]) => value === (data.settings?.zh_convert ?? 'off'));
  return [['', tr('跟随默认设置（{name}）', { name: def ? def[1] : tr('不转换') })], ...all];
}

/** inherit / direct / one entry per proxy ('p' + id). */
export function networkOptions(): Opt[] {
  const def = data.proxies.find((p) => p.id === data.settings?.default_proxy_id);
  return [
    ['inherit', tr('跟随默认设置（{name}）', { name: def ? def.name : tr('直连') })],
    ['direct', tr('直连')],
    ...data.proxies.map((p): Opt => [`p${p.id}`, tr('代理 {name}', { name: p.name })]),
  ];
}

/** Languages to translate into, each named in itself (like the interface languages). */
export const TARGETS: Opt[] = [
  ['zh-Hans', '简体中文', 'zh-Hans'],
  ['zh-Hant', '繁體中文', 'zh-Hant'],
  ['en', 'English', 'en'],
  ['ja', '日本語', 'ja'],
  ['ko', '한국어', 'ko'],
  ['fr', 'Français', 'fr'],
  ['de', 'Deutsch', 'de'],
  ['es', 'Español', 'es'],
  ['pt', 'Português', 'pt'],
  ['it', 'Italiano', 'it'],
  ['ru', 'Русский', 'ru'],
  ['vi', 'Tiếng Việt', 'vi'],
  ['th', 'ไทย', 'th'],
  ['id', 'Bahasa Indonesia', 'id'],
];
export const targetName = (code: string): string => TARGETS.find((t) => t[0] === code)?.[1] ?? code;
/** The translation services by their own names. */
export const SERVICE: Record<string, string> = {
  azure: 'Azure Translator',
  openai: 'OpenAI-compatible',
  anthropic: 'Anthropic',
};
