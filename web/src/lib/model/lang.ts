// Switching the interface language. Pure: the catalog is fetched through `load`.

export type Lang = 'zh-CN' | 'en';
export type LangPref = 'auto' | Lang;
export type Message = string | { one?: string; other: string };
export type Catalog = Record<string, Message>;

/**
 * English needs its catalog first; Chinese is the source text and needs nothing. `choose()` resolves with the
 * language to switch to, or null when nothing must change: a newer choice was made meanwhile, or the catalog could
 * not be read (the interface stays as it is, and asking for English again tries again).
 */
export function createLangSwitch(load: () => Promise<Catalog>) {
  let n = 0;
  return {
    catalog: null as Catalog | null,
    async choose(lang: Lang): Promise<Lang | null> {
      const mine = ++n;
      if (lang === 'zh-CN' || this.catalog) return lang;
      let got: Catalog | null = null;
      try {
        got = await load();
      } catch {
        // offline: keep what is on screen rather than show English msgids that are Chinese
      }
      if (got) this.catalog = got;
      if (mine !== n) return null;
      return got ? 'en' : null;
    },
  };
}
