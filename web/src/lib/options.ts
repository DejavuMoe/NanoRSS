// Dropdown options shared by the add dialog and the feed editor.

import { tr } from './i18n.svelte';
import { data } from './stores/data.svelte';

// what the options stand for when a form is sent
export { folderId, network, networkValue } from './model/feeds.ts';

/** [value, label, lang?] */
export type Opt = [value: string, label: string, lang?: string];

export const folderOptions = (): Opt[] => [['', tr('未分类')], ...data.folders.map((f): Opt => [String(f.id), f.name])];

/** inherit / direct / one entry per proxy ('p' + id). */
export function networkOptions(): Opt[] {
  const def = data.proxies.find((p) => p.id === data.settings?.default_proxy_id);
  return [
    ['inherit', tr('跟随默认设置（{name}）', { name: def ? def.name : tr('直连') })],
    ['direct', tr('直连')],
    ...data.proxies.map((p): Opt => [`p${p.id}`, tr('代理 {name}', { name: p.name })]),
  ];
}
