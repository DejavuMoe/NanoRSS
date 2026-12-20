// The General and Translation pages' forms, and their way to and from what the server stores.

import type { Settings, TranslateProvider, ZhConvert } from '../api/types';

/** The fields the Translation page edits; the General page leaves them alone. */
const TRANSLATE = [
  'translate_provider',
  'translate_target',
  'translate_region',
  'translate_titles',
  'translate_max_chars',
  'translate_openai_base',
  'translate_openai_model',
  'translate_anthropic_base',
  'translate_anthropic_model',
] as const;
type TranslateKey = (typeof TRANSLATE)[number];

/**
 * Minutes instead of seconds, the default proxy as the dropdown's value ('' is a direct connection), '' for a
 * User-Agent that is not set. It has no `default_proxy_id` on purpose: a form is not `Settings`, so it cannot be
 * turned into a form a second time (that divided the interval by 60 again when a change was discarded).
 */
export type SettingsForm = Omit<Settings, 'default_proxy_id' | 'default_user_agent' | 'user_agent' | 'zh_convert' | TranslateKey> & {
  proxy: string;
  user_agent: string;
  /** the dropdown's value: one of `ZhConvert` */
  zh_convert: string;
};

export function settingsForm(s: Settings): SettingsForm {
  // `default_user_agent` is the server's to say: it is shown, never sent
  const { default_proxy_id, default_user_agent: _, ...all } = s;
  const rest: Partial<Settings> = { ...all };
  for (const k of TRANSLATE) delete rest[k];
  return { ...(rest as Omit<SettingsForm, 'proxy' | 'user_agent'>), default_interval: s.default_interval / 60, proxy: default_proxy_id ? String(default_proxy_id) : '', user_agent: s.user_agent ?? '' };
}

/** The body of `PATCH /settings`. */
export function settingsPatch(f: SettingsForm): Omit<Settings, 'default_user_agent' | TranslateKey> {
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
export function mergeSettings<T extends object>(current: T, sent: T, saved: T): T {
  // Keep the saved key order for the form and draft JSON comparisons.
  const edits = Object.entries(current).filter(([key, value]) => value !== sent[key as keyof T]);
  return { ...saved, ...Object.fromEntries(edits) };
}

/** The Translation page's form: dropdown values as strings, '' for the global Azure resource. */
export interface TranslateForm {
  translate_provider: string;
  translate_target: string;
  translate_region: string;
  translate_titles: boolean;
  translate_max_chars: number;
  translate_openai_base: string;
  translate_openai_model: string;
  translate_anthropic_base: string;
  translate_anthropic_model: string;
}

export const translateForm = (s: Settings): TranslateForm => ({
  translate_provider: s.translate_provider,
  translate_target: s.translate_target,
  translate_region: s.translate_region ?? '',
  translate_titles: s.translate_titles,
  translate_max_chars: s.translate_max_chars,
  translate_openai_base: s.translate_openai_base,
  translate_openai_model: s.translate_openai_model,
  translate_anthropic_base: s.translate_anthropic_base,
  translate_anthropic_model: s.translate_anthropic_model,
});

/** The body of `PATCH /settings` for the Translation page. */
export const translatePatch = (f: TranslateForm): Pick<Settings, TranslateKey> => ({
  ...f,
  translate_provider: f.translate_provider as TranslateProvider,
  translate_region: f.translate_region.trim() || null,
  translate_max_chars: Number(f.translate_max_chars),
  translate_openai_base: f.translate_openai_base.trim(),
  translate_openai_model: f.translate_openai_model.trim(),
  translate_anthropic_base: f.translate_anthropic_base.trim(),
  translate_anthropic_model: f.translate_anthropic_model.trim(),
});
