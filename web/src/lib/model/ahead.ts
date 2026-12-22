// Which part of a long article to translate next, so that it is there before the reader is (docs/design.md §5.9).
// Pure: the view measures, this decides.

import type { TranslationPart } from '../api/types';

/** Parts translated beyond the ones on screen, at most: a fast scroll does not set off the whole article. */
const LEAD = 2;
/** How many times the expected wait a part is started before the reader gets there. */
const MARGIN = 1.5;
/** "Reading on" means having scrolled down within this time (ms). */
const RECENT = 10_000;
/** A pause longer than this is not reading (ms). */
const PAUSE = 30_000;
/** Over how much time the pace is averaged (ms). */
const SMOOTH = 20_000;

/** Where the parts are, against the scroller's window: `top` and `bottom` of each from the window's top edge. */
export interface Geometry {
  parts: { top: number; bottom: number }[];
  height: number;
}

/** What the reader's scrolling says. */
export interface Pace {
  /** px per ms, downwards; pauses included */
  speed: number;
  /** the last scroll went up */
  up: boolean;
  /** when the reader last scrolled down */
  downAt: number;
  top: number;
  at: number;
}

export const newPace = (top: number, at: number): Pace => ({ speed: 0, up: false, downAt: -Infinity, top, at });

/** The pace after a scroll to `top`. A jump over more than a window, or one after a long pause, says nothing. */
export function scrolled(p: Pace, top: number, at: number, height: number): Pace {
  const d = top - p.top;
  const dt = at - p.at;
  if (!d || dt <= 0) return { ...p, top };
  const jump = Math.abs(d) > height;
  const next: Pace = { ...p, top, at, up: d < 0, downAt: d > 0 && !jump ? at : p.downAt };
  if (d > 0 && !jump && dt <= PAUSE) {
    // a dragged scrollbar arrives as many small steps: nobody reads faster than a window per second
    const rate = Math.min(d / dt, height / 1000);
    next.speed += (rate - p.speed) * (1 - Math.exp(-dt / SMOOTH));
  }
  return next;
}

/** Milliseconds per character, averaged with what the service just took. */
export const learn = (known: number | null, ms: number, chars: number): number | null =>
  chars > 0 ? (known == null ? ms / chars : (known + ms / chars) / 2) : known;

export interface Next {
  idx: number;
  /** nobody is looking at it yet */
  ahead: boolean;
}

/**
 * The next part to ask for. What is on screen comes first; then the next one below, when it is near or the reader will
 * be there before it is done; a part above (jumped over) only when scrolling back up to it. `lead`: this one without
 * waiting for the reader to come near. `skip`: parts that failed, left for the reader to try again.
 */
export function nextPart(
  parts: readonly Pick<TranslationPart, 'translated' | 'chars'>[],
  geo: Geometry,
  pace: Pace,
  now: number,
  msPerChar: number | null,
  lead: number | null,
  skip: (idx: number) => boolean,
): Next | null {
  if (geo.parts.length !== parts.length) return null;
  const open = (i: number): boolean => !parts[i]!.translated && !skip(i);
  const shown = geo.parts.map((p) => p.bottom > 0 && p.top < geo.height);
  const on = shown.findIndex((s, i) => s && open(i));
  if (on >= 0) return { idx: on, ahead: false };
  if (pace.up) {
    for (let i = parts.length - 1; i >= 0; i--) {
      const { bottom } = geo.parts[i]!;
      if (bottom <= 0 && open(i)) {
        if (-bottom < geo.height) return { idx: i, ahead: true };
        break;
      }
    }
  }
  const last = shown.lastIndexOf(true);
  if (lead != null && parts[lead] && open(lead)) return { idx: lead, ahead: true };
  const below = parts.findIndex((_, i) => geo.parts[i]!.top >= geo.height && open(i));
  if (below < 0 || last < 0 || below > last + LEAD) return null;
  const far = geo.parts[below]!.top - geo.height;
  if (far < 1.5 * geo.height) return { idx: below, ahead: true };
  const reading = now - pace.downAt < RECENT && pace.speed > 0 && msPerChar != null;
  return reading && far / pace.speed < msPerChar * parts[below]!.chars * MARGIN ? { idx: below, ahead: true } : null;
}
