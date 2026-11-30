// Dropdown options shared by the add dialog and the feed editor.

import type { ProxyMode } from './api/types';
import { tr } from './i18n.svelte';
import { data } from './stores/data.svelte';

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

export const networkValue = (mode: ProxyMode, id: number | null): string => (mode === 'proxy' ? `p${id}` : mode);

export function network(v: string): { proxy_mode: ProxyMode; proxy_id: number | null } {
  return v.startsWith('p') ? { proxy_mode: 'proxy', proxy_id: Number(v.slice(1)) } : { proxy_mode: v as ProxyMode, proxy_id: null };
}

export const folderId = (v: string): number | null => (v ? Number(v) : null);
