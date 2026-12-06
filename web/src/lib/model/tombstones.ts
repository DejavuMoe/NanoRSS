// Unsubscribed feeds: what each was is kept (id -> `created_at`) so that an answer asked for before it went cannot
// bring it back. The server reuses the id of a deleted feed, so the id alone names no feed: a new subscription that
// took the id has another `created_at` and is never held back, while a late answer about the deleted one still is.
// (The address cannot be part of the identity: an edit in flight may have changed it.) Pure: no runes, no DOM
// (see ./README.md).

/** The unsubscribed feeds: id -> the `created_at` of the feed that had it. */
export type Gone = ReadonlyMap<number, number>;

type Named = { id: number; created_at: number };

/** `f` is (a copy of) a feed that was unsubscribed. */
export const blocks = (gone: Gone, f: Named): boolean => gone.get(f.id) === f.created_at;

/** `feeds` without the unsubscribed ones. */
export const live = <F extends Named>(feeds: readonly F[], gone: Gone): F[] => feeds.filter((f) => !blocks(gone, f));

/**
 * `current` with the feeds of a late reply (an edit, a bulk change) put in. An unsubscribed one is not brought back,
 * and is dropped before the merge: it must not replace a new feed that took its id.
 */
export const merged = <F extends Named>(current: readonly F[], updates: readonly F[], gone: Gone): F[] =>
  live([...new Map([...current, ...live(updates, gone)].map((f) => [f.id, f])).values()], gone);
