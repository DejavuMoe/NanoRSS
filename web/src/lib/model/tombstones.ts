// Unsubscribed feeds: what each was is kept (id -> `created_at`) so that an answer asked for before it went cannot
// bring it back. The server reuses the id of a deleted feed, so the id alone names no feed: a new subscription that
// took the id was made later and is never held back, while a late answer about the deleted one still is. A feed the
// page subscribed itself is new whatever went under its id, even within the same second (the store forgets its
// tombstone). (The address cannot be part of the identity: an edit in flight may have changed it.) Pure: no runes,
// no DOM.

/** The unsubscribed feeds: id -> the `created_at` of the newest feed that had it. */
export type Gone = ReadonlyMap<number, number>;

type Named = { id: number; created_at: number };

/** Record feeds that went. A tombstone is never moved back in time: it holds back every feed made up to it. */
export function bury(gone: Map<number, number>, feeds: readonly Named[]): void {
  for (const f of feeds) gone.set(f.id, Math.max(f.created_at, gone.get(f.id) ?? -Infinity));
}

/** `f` is (a copy of) a feed that was unsubscribed: it has a tombstone's id and was not made after it. */
export function blocks(gone: Gone, f: Named): boolean {
  const at = gone.get(f.id);
  return at !== undefined && f.created_at <= at;
}

/** `feeds` without the unsubscribed ones. */
export const live = <F extends Named>(feeds: readonly F[], gone: Gone): F[] => feeds.filter((f) => !blocks(gone, f));

/**
 * `current` with the feeds of a late reply (an edit, a bulk change) put in. An unsubscribed one is not brought back,
 * and is dropped before the merge: it must not replace a new feed that took its id.
 */
export const merged = <F extends Named>(current: readonly F[], updates: readonly F[], gone: Gone): F[] =>
  live([...new Map([...current, ...live(updates, gone)].map((f) => [f.id, f])).values()], gone);
