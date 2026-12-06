// A short result said in place, then gone. Pure: no runes, no DOM (see ./README.md).

type Timer = (fn: () => void, ms: number) => unknown;

/**
 * Texts by key, written into `texts` (a `$state` record in the app). Each key counts its messages, and a timer only
 * clears the message it was started for: the same words said twice within the time are one message that lasts from
 * the second saying, not one the first timer cuts short.
 */
export function flasher(texts: Record<string, string>, after: Timer = setTimeout) {
  const live = new Map<string, { text: string; seq: number }>();
  let seq = 0;
  return {
    say(key: string, text: string, ms: number): void {
      const mine = { text, seq: ++seq };
      live.set(key, mine);
      texts[key] = text;
      after(() => {
        if (live.get(key) !== mine) return;
        live.delete(key);
        delete texts[key];
      }, ms);
    },
    /** Everything said is gone (signed out). */
    clear(): void {
      live.clear();
      for (const key of Object.keys(texts)) delete texts[key];
    },
  };
}
