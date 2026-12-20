// The General page's form, and its way to and from what the server stores.

import type { Settings, ZhConvert } from '../api/types';

/**
 * Minutes instead of seconds, the default proxy as the dropdown's value ('' is a direct connection), '' for a
 * User-Agent that is not set. It has no `default_proxy_id` on purpose: a form is not `Settings`, so it cannot be
 * turned into a form a second time (that divided the interval by 60 again when a change was discarded).
 */
export type SettingsForm = Omit<Settings, 'default_proxy_id' | 'default_user_agent' | 'user_agent' | 'zh_convert'> & {
  proxy: string;
  user_agent: string;
  /** the dropdown's value: one of `ZhConvert` */
  zh_convert: string;
};

export function settingsForm(s: Settings): SettingsForm {
  // `default_user_agent` is the server's to say: it is shown, never sent
  const { default_proxy_id, default_user_agent: _, ...rest } = s;
  return { ...rest, default_interval: s.default_interval / 60, proxy: default_proxy_id ? String(default_proxy_id) : '', user_agent: s.user_agent ?? '' };
}

/** The body of `PATCH /settings`. */
export function settingsPatch(f: SettingsForm): Omit<Settings, 'default_user_agent'> {
  const { proxy, ...rest } = f;
  return {
    ...rest,
    default_interval: Number(f.default_interval) * 60,
    default_proxy_id: proxy ? Number(proxy) : null,
    user_agent: f.user_agent.trim() || null,
    zh_convert: f.zh_convert as ZhConvert,
  };
}

/** The form without a default proxy that was deleted: the choice goes back to what is saved (`saved`). */
export const withoutProxy = (f: SettingsForm, id: number, saved: string): SettingsForm => (f.proxy === String(id) ? { ...f, proxy: saved } : f);

/**
 * Apply a completed save onto the form on screen without clobbering fields the user edited while the save was in
 * flight: unchanged fields take `saved`, fields edited since `sent` keep `current`.
 */
export function mergeSettings(current: SettingsForm, sent: SettingsForm, saved: SettingsForm): SettingsForm {
  // Keep the saved key order for the form and draft JSON comparisons.
  const edits = Object.entries(current).filter(([key, value]) => value !== sent[key as keyof SettingsForm]);
  return { ...saved, ...Object.fromEntries(edits) };
}
