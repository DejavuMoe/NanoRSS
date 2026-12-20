// The reader's entry list, the open entry and its full text, as explicit states. Pure: no runes, no DOM, and
// everything it needs from outside comes through `EntriesIO`, so the transitions run under `node --test`.
// The store (../stores/entries.svelte.ts) wraps the object in $state; errors are kept as thrown and worded by
// the view (errorText), so they follow the interface language.

import type { EntryDetail, EntryPage, EntrySummary, Translation, View } from '../api/types';
import { latest } from './async.ts';

export interface Scope {
  view: View;
  feedId?: number;
  folderId?: number;
}

/** What the list is doing. `items` stay on screen in every state but 'loading'. */
export type ListState =
  | { is: 'loading' } // the first page of a scope
  | { is: 'reloading' } // the same scope again; the current items stay until the answer arrives
  | { is: 'ready' }
  | { is: 'failed'; error: unknown }
  | { is: 'more' } // the next page
  | { is: 'more-failed' };

export type DetailState =
  | { is: 'none' }
  | { is: 'loading'; id: number }
  | { is: 'ready'; entry: EntryDetail }
  | { is: 'failed'; id: number; error: unknown };

/** Fetching the open entry's own page. Which text is shown once it exists is `showFull`. */
export type FullState = { is: 'idle' } | { is: 'fetching' } | { is: 'failed'; error: unknown };

/** Translating the open entry. Whether a translation is shown once it exists is `showTr`. */
export type TrState = { is: 'idle' } | { is: 'translating' } | { is: 'failed'; error: unknown };

export interface EntriesIO {
  api: <T>(method: 'GET' | 'POST' | 'PATCH', path: string, body?: unknown) => Promise<T>;
  /** Optimistic counter changes, and the server's numbers when a guess has to be thrown away. */
  unread: (feedId: number, delta: number) => void;
  starred: (delta: number) => void;
  recount: () => Promise<void>;
  markReadOnOpen: () => boolean;
  /** The folder a feed is in, to tell whether an open entry belongs to a folder's scope. */
  folderOf?: (feedId: number) => number | null | undefined;
}

/**
 * A field of one entry (`read` or `starred`) while changes to it are on their way. What is on screen moves at
 * once; the changes are sent one at a time, in order, and a change the server already has is not sent again.
 */
interface Pending {
  id: number;
  field: 'read' | 'starred';
  feedId: number;
  /** what the server last confirmed */
  confirmed: boolean;
  /** what is on screen (the counters were moved by every change to it) */
  shown: boolean;
  /** number of the latest change */
  n: number;
  /** the changes not yet answered, one after another */
  chain: Promise<void>;
}

/** The single active list highlight: keyboard cursor (`n`/`p`) takes precedence over the open article. */
export const activeEntryId = (selectedId: number | null, entryId: number | null): number | null => selectedId ?? entryId;

/** The key a reader refresh runs under: a feed refresh follows the feed across Unread/All toggles. */
export const refreshKey = (s: Scope): string => (s.feedId != null ? `feed:${s.feedId}` : JSON.stringify(s));

function query(s: Scope): URLSearchParams {
  const q = new URLSearchParams({ view: s.view });
  if (s.feedId != null) q.set('feed_id', String(s.feedId));
  if (s.folderId != null) q.set('folder_id', String(s.folderId));
  return q;
}

export function createEntries(io: EntriesIO) {
  const lists = latest();
  const details = latest();
  const fulltext = latest();
  const translating = latest();
  let listRevision = 0;
  let epoch = 0;
  /** Per entry and field (`read12`), the changes that are on their way. */
  const pending = new Map<string, Pending>();
  /**
   * Where each loaded entry sits in `items`, so `more` drops repeats and `find` answers without a scan. Items are only
   * ever appended or replaced as a whole (here), so a position never moves. It lives in this closure, not on the
   * `$state` object: `items[i]` is read through the proxy, which keeps views tracking the entry they got.
   */
  const index = new Map<number, number>();
  const place = (from: number, list: EntrySummary[]): void => list.forEach((e, i) => index.set(e.id, from + i));
  // A GET can outlive the PATCH it overlaps. Keep its changes only until that GET settles.
  const readers = new Set<Map<string, boolean>>();
  const reading = () => {
    const changes = new Map<string, boolean>();
    for (const [key, p] of pending) changes.set(key, p.shown);
    readers.add(changes);
    return changes;
  };
  const remember = (key: string, value: boolean): void => {
    for (const changes of readers) changes.set(key, value);
  };
  const apply = (e: EntrySummary, changes: Map<string, boolean>): void => {
    e.read = changes.get(`read${e.id}`) ?? e.read;
    e.starred = changes.get(`starred${e.id}`) ?? e.starred;
  };

  return {
    scope: { view: 'unread' } as Scope,
    items: [] as EntrySummary[],
    next: null as string | null,
    /** Newest position seen when the list was loaded (for "mark all read"). */
    newest: null as string | null,
    list: { is: 'loading' } as ListState,
    /** Keyboard / highlight position. */
    selectedId: null as number | null,
    detail: { is: 'none' } as DetailState,
    full: { is: 'idle' } as FullState,
    showFull: true,
    tr: { is: 'idle' } as TrState,
    showTr: true,

    /** Load the first page of a scope; `keep` leaves the current list visible until the new one arrives. */
    async load(scope: Scope, keep = false): Promise<void> {
      const current = lists.begin();
      listRevision++;
      this.scope = scope;
      if (!keep) {
        this.items = [];
        index.clear();
        this.next = this.newest = this.selectedId = null;
      }
      this.list = { is: keep && this.items.length ? 'reloading' : 'loading' };
      const changes = reading();
      try {
        const page = await io.api<EntryPage>('GET', `/entries?${query(scope)}`);
        if (!current()) return;
        for (const e of page.items) apply(e, changes);
        this.items = page.items;
        index.clear();
        place(0, page.items);
        this.next = page.next_cursor;
        this.newest = page.newest_cursor;
        this.list = { is: 'ready' };
      } catch (error) {
        if (current()) this.list = { is: 'failed', error };
      } finally {
        readers.delete(changes);
      }
    },

    async more(): Promise<void> {
      if (!this.next || (this.list.is !== 'ready' && this.list.is !== 'more-failed')) return;
      const current = lists.begin();
      const q = query(this.scope);
      q.set('cursor', this.next);
      this.list = { is: 'more' };
      const changes = reading();
      try {
        const page = await io.api<EntryPage>('GET', `/entries?${q}`);
        if (!current()) return;
        const fresh = page.items.filter((e) => !index.has(e.id));
        for (const e of fresh) apply(e, changes);
        place(this.items.length, fresh);
        this.items.push(...fresh);
        this.next = page.next_cursor;
        this.list = { is: 'ready' };
      } catch {
        if (current()) this.list = { is: 'more-failed' };
      } finally {
        readers.delete(changes);
      }
    },

    /** Position of an entry in `items`, -1 when it is not loaded. Reading `length` makes a caller follow later pages. */
    indexOf(id: number | null): number {
      void this.items.length;
      return index.get(id ?? 0) ?? -1;
    },

    find(id: number): EntrySummary | undefined {
      const i = this.indexOf(id);
      return i < 0 ? undefined : this.items[i];
    },

    /** The loaded detail of this entry, if it is the one open. */
    detailOf(id: number | null): EntryDetail | null {
      return this.detail.is === 'ready' && this.detail.entry.id === id ? this.detail.entry : null;
    },

    /** Load the full entry; marks it read when the setting says so. Moving the highlight meanwhile changes nothing. */
    async open(id: number): Promise<void> {
      this.selectedId = id;
      if (this.detailOf(id) || (this.detail.is === 'loading' && this.detail.id === id)) return;
      const current = details.begin();
      this.detail = { is: 'loading', id };
      fulltext.cancel();
      this.full = { is: 'idle' };
      this.showFull = true;
      translating.cancel();
      this.tr = { is: 'idle' };
      this.showTr = true;
      const changes = reading();
      try {
        const entry = await io.api<EntryDetail>('GET', `/entries/${id}`);
        if (!current()) return;
        apply(entry, changes);
        this.detail = { is: 'ready', entry };
      } catch (error) {
        if (current()) this.detail = { is: 'failed', id, error };
        return;
      } finally {
        readers.delete(changes);
      }
      // a failure to mark it read is not a failure to open it: the entry simply stays unread
      if (io.markReadOnOpen()) await this.setRead(id, true).catch(() => {});
    },

    close(): void {
      details.cancel();
      fulltext.cancel();
      this.detail = { is: 'none' };
      this.full = { is: 'idle' };
      translating.cancel();
      this.tr = { is: 'idle' };
    },

    reset(): void {
      epoch++;
      lists.cancel();
      pending.clear();
      readers.clear();
      this.close();
      this.items = [];
      index.clear();
      this.next = this.newest = this.selectedId = null;
      this.list = { is: 'loading' };
    },

    /** The full-text button: fetch the article's own page, or switch between it and what the feed sent. */
    async toggleFull(): Promise<boolean> {
      const d = this.detail.is === 'ready' ? this.detail.entry : null;
      if (!d || this.full.is === 'fetching') return false;
      if (d.full_html) {
        this.showFull = !this.showFull;
        return true;
      }
      this.full = { is: 'fetching' };
      const mine = fulltext.begin();
      try {
        const full = await io.api<EntryDetail>('POST', `/entries/${d.id}/fulltext`);
        if (!mine()) return false;
        d.full_html = full.full_html;
        this.showFull = true;
        this.full = { is: 'idle' };
      } catch (error) {
        if (!mine()) return false;
        this.full = { is: 'failed', error };
      }
      return true;
    },

    /** The body the reader shows: the full text while it is on, else what the feed sent. */
    shownBody(d: EntryDetail): 'full' | 'content' {
      return d.full_html && this.showFull ? 'full' : 'content';
    },

    /** The kept translation of the body that is shown, if there is one. */
    translationOf(d: EntryDetail | null): Translation | null {
      const t = d?.translation;
      return d && t && t.body === this.shownBody(d) ? t : null;
    },

    /**
     * The translate button: translate what is shown, or switch between a kept translation and the original (no
     * request). `again`: ask for a new one even if the kept one still fits (it is stale, or by another model).
     */
    async toggleTranslation(again = false): Promise<boolean> {
      const d = this.detail.is === 'ready' ? this.detail.entry : null;
      if (!d || this.tr.is === 'translating') return false;
      if (!again && this.translationOf(d)) {
        this.showTr = !this.showTr;
        this.tr = { is: 'idle' };
        return true;
      }
      this.tr = { is: 'translating' };
      const mine = translating.begin();
      try {
        const got = await io.api<EntryDetail>('POST', `/entries/${d.id}/translation`, {
          body: this.shownBody(d),
          force: again,
        });
        if (!mine()) return false;
        d.translation = got.translation;
        const item = this.find(d.id);
        if (item && got.translation) item.title_translated = got.translation.title;
        this.showTr = true;
        this.tr = { is: 'idle' };
      } catch (error) {
        if (!mine()) return false;
        this.tr = { is: 'failed', error };
      }
      return true;
    },

    /**
     * Change `read` or `starred` at once and tell the server. Changes to one field of one entry are sent one at a
     * time, in order, so the server ends with the last one. When the server refuses the latest change, what it
     * last confirmed is put back (and the counters are read again); a refusal of a change that a newer one has
     * replaced is left to that newer one. A double toggle while offline therefore never inverts what is shown.
     */
    set(id: number, field: 'read' | 'starred', value: boolean): Promise<void> {
      const entry = this.find(id) ?? this.detailOf(id);
      const key = `${field}${id}`;
      let p = pending.get(key);
      const now = p ? p.shown : entry?.[field];
      if (now == null || now === value) return Promise.resolve();
      const show = (v: boolean): void => {
        remember(key, v);
        const item = this.find(id);
        if (item) item[field] = v;
        const open = this.detailOf(id);
        if (open) open[field] = v;
        if (!p || p.shown === v) return;
        p.shown = v;
        if (field === 'read') io.unread(p.feedId, v ? -1 : 1);
        else io.starred(v ? 1 : -1);
      };
      const idle = !p;
      if (!p) pending.set(key, (p = { id, field, feedId: entry?.feed_id ?? 0, confirmed: now, shown: now, n: 0, chain: Promise.resolve() }));
      const mine = ++p.n;
      const owner = epoch;
      const it = p;
      show(value);
      const send = async (): Promise<void> => {
        // a newer change replaced this one before it was sent, or the server already has this value
        if (owner !== epoch || mine !== it.n || it.confirmed === value) return;
        try {
          await io.api<void>('PATCH', `/entries/${id}`, { [field]: value });
          it.confirmed = value;
        } catch (e) {
          if (owner !== epoch || mine !== it.n) return;
          show(it.confirmed);
          void io.recount().catch(() => {});
          throw e;
        }
      };
      // nothing is on its way: send at once, else after what is
      const run = idle ? send() : it.chain.then(send);
      it.chain = run
        .catch(() => {})
        .then(() => {
          if (owner === epoch && mine === it.n && pending.get(key) === it) pending.delete(key);
        });
      return run;
    },
    setRead(id: number, read: boolean): Promise<void> {
      return this.set(id, 'read', read);
    },
    setStarred(id: number, starred: boolean): Promise<void> {
      return this.set(id, 'starred', starred);
    },

    /** "Mark all read" has something to send: the first page of the scope is on screen, with its newest position. */
    canMarkAll(): boolean {
      return this.newest != null && (this.list.is === 'ready' || this.list.is === 'more' || this.list.is === 'more-failed');
    },

    /** The entry is one that "mark all read" in this scope reaches. */
    inScope(e: Pick<EntrySummary, 'id' | 'feed_id' | 'starred'>, scope?: Scope): boolean {
      const s = scope ?? this.scope;
      if (s === this.scope && this.find(e.id)) return true;
      if (s.view === 'starred' && !e.starred) return false;
      if (s.feedId != null) return e.feed_id === s.feedId;
      if (s.folderId != null) return io.folderOf?.(e.feed_id) === s.folderId;
      return true;
    },

    /** Everything in scope up to the newest entry seen; later arrivals stay unread. Nothing is sent before that is known. */
    async markAllRead(): Promise<number> {
      if (!this.canMarkAll()) return 0;
      const s = this.scope;
      const owner = epoch;
      const revision = listRevision;
      const detail = this.detail;
      const opened = detail.is === 'ready' && this.inScope(detail.entry, s);
      const body = { scope: { view: s.view, feed_id: s.feedId ?? null, folder_id: s.folderId ?? null }, before: this.newest };
      const { marked } = await io.api<{ marked: number }>('POST', '/entries/mark-read', body);
      if (owner !== epoch) return marked;
      // Invalidate any in-scope in-flight `read` mutations so a later failure cannot revert an entry to unread.
      for (const [key, p] of pending) {
        if (p.field !== 'read') continue;
        const known = this.find(p.id) ?? this.detailOf(p.id);
        if (!this.inScope({ id: p.id, feed_id: p.feedId, starred: known?.starred ?? false }, s)) continue;
        p.confirmed = true;
        p.shown = true;
        remember(key, true);
        p.n++;
        pending.delete(key);
      }
      if (revision === listRevision) {
        // Cancel any in-flight `more()` whose items were fetched before `mark-read` ran.
        if (this.list.is === 'more') {
          lists.cancel();
          this.list = { is: 'ready' };
        }
        for (const e of this.items) {
          e.read = true;
          if (readers.size) remember(`read${e.id}`, true);
        }
        if (opened && detail === this.detail && detail.is === 'ready') detail.entry.read = true;
      }
      await io.recount();
      return marked;
    },
  };
}
