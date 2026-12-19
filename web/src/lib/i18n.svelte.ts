// Interface language (zh-CN, en). Source strings are the Chinese text (gettext style):
// tr('<zh-CN source>', { name }). English lives in /i18n/en.json (fetched only when needed),
// keyed by the Chinese msgid; a value may be { one, other } chosen by vars.n. trc(context, msgid)
// disambiguates one source string with two meanings (catalog key 'context|msgid').
// A missing entry falls back to the msgid, so an untranslated string is visible, never blank.

import { createLangSwitch, type Catalog, type Lang, type LangPref, type Message } from './model/lang.ts';

export type { Lang, LangPref } from './model/lang.ts';
type Vars = Record<string, string | number | null | undefined>;

const KEY = 'nanorss.lang';

function storedPref(): LangPref {
  try {
    const v = localStorage.getItem(KEY);
    return v === 'zh-CN' || v === 'en' ? v : 'auto';
  } catch {
    return 'auto';
  }
}

/** 'auto' follows the browser's language list; anything neither Chinese nor English gets English. */
function resolve(pref: LangPref): Lang {
  if (pref !== 'auto') return pref;
  for (const l of navigator.languages?.length ? navigator.languages : [navigator.language || '']) {
    if (/^zh\b/i.test(l)) return 'zh-CN';
    if (/^en\b/i.test(l)) return 'en';
  }
  return 'en';
}

async function englishCatalog(): Promise<Catalog> {
  const res = await fetch('/i18n/en.json', { credentials: 'same-origin' });
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return (await res.json()) as Catalog;
}

class I18n {
  /** Active preference currently rendered on screen; starts as `'zh-CN'` until `boot()` / `set()` loads a catalog. */
  pref = $state<LangPref>('zh-CN');
  lang = $state<Lang>('zh-CN');
  /** Read whole, never edited: a frozen-in-place object needs no deep proxy. */
  catalog = $state.raw<Record<string, Message>>({});
  private plural = new Intl.PluralRules('en');
  nf = $derived(new Intl.NumberFormat(this.lang));

  private switcher = createLangSwitch(englishCatalog);

  /** Apply the stored preference at startup without discarding it from localStorage if the catalog fetch fails. */
  async boot(): Promise<void> {
    await this.set(storedPref(), false);
  }

  /**
   * Apply a preference: loads the English catalog first, so the switch happens in one paint. When the catalog
   * cannot be read nothing changes (the interface stays readable, and choosing English again tries again).
   */
  async set(pref: LangPref, persist = true): Promise<void> {
    const lang = await this.switcher.choose(resolve(pref));
    if (!lang) return;
    if (this.switcher.catalog) this.catalog = this.switcher.catalog;
    this.pref = pref;
    this.lang = lang;
    document.documentElement.lang = lang;
    if (!persist) return;
    try {
      if (pref === 'auto') localStorage.removeItem(KEY);
      else localStorage.setItem(KEY, pref);
    } catch {
      // storage blocked: the choice lasts for this page only
    }
  }

  tr(msgid: string, vars?: Vars, key?: string): string {
    const m = this.lang === 'zh-CN' ? undefined : this.catalog[key ?? msgid];
    let s: string;
    if (m == null) s = msgid;
    else if (typeof m === 'string') s = m;
    else s = (m as Record<string, string>)[this.plural.select(typeof vars?.n === 'number' ? vars.n : 0)] ?? m.other;
    if (!vars) return s;
    // a placeholder that is not named in `vars` stays as it is (ui/Rich.svelte puts markup there)
    return s.replace(/\{(\w+)\}/g, (m, k: string) => {
      const v = vars[k];
      return !(k in vars) ? m : v == null ? '' : typeof v === 'number' ? this.nf.format(v) : v;
    });
  }
}

export const i18n = new I18n();
export const tr = (msgid: string, vars?: Vars): string => i18n.tr(msgid, vars);
export const trc = (ctx: string, msgid: string, vars?: Vars): string => i18n.tr(msgid, vars, `${ctx}|${msgid}`);
