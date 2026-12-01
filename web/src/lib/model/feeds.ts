// What the subscriptions page lists.

import type { Feed } from '../api/types';

type Row = Pick<Feed, 'id' | 'title' | 'url' | 'folder_id' | 'enabled' | 'error_count'>;

/** Paused, or its last fetch failed. */
export const hasProblem = (f: Pick<Feed, 'enabled' | 'error_count'>): boolean => !f.enabled || f.error_count > 0;

/** The group a feed is listed under: its folder's id, or 'none'. */
export const groupKey = (f: Pick<Feed, 'folder_id'>): string => (f.folder_id == null ? 'none' : String(f.folder_id));

/** The feeds that have a problem right now: what the problems tab starts from when it is chosen. */
export const problemIds = (feeds: readonly Row[]): Set<number> => new Set(feeds.filter(hasProblem).map((f) => f.id));

export interface Shown {
  query: string;
  /** 'all', 'none' (no folder) or a folder id */
  folder: string;
  /**
   * `null` lists every feed. A set is the problems tab: the feeds that had a problem when it was chosen. One that
   * recovers keeps its row, now saying it is fine, instead of leaving while it is being worked on; one that
   * breaks meanwhile joins.
   */
  kept: ReadonlySet<number> | null;
}

export function shown<F extends Row>(feeds: readonly F[], by: Shown): F[] {
  const q = by.query.trim().toLowerCase();
  return feeds.filter(
    (f) =>
      (!by.kept || by.kept.has(f.id) || hasProblem(f)) &&
      (by.folder === 'all' || groupKey(f) === by.folder) &&
      (!q || f.title.toLowerCase().includes(q) || f.url.toLowerCase().includes(q)),
  );
}
