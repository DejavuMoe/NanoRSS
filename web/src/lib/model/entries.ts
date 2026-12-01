// The reader's entry list, the open entry and its full text, as explicit states. Pure: no runes, no DOM, and
// everything it needs from outside comes through `EntriesIO`, so the transitions run under `node --test`.
// The store (../stores/entries.svelte.ts) wraps the object in $state; errors are kept as thrown and worded by
// the view (errorText), so they follow the interface language.

import type { EntryDetail, EntryPage, EntrySummary, View } from '../api/types';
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

export interface EntriesIO {
  api: <T>(method: 'GET' | 'POST' | 'PATCH', path: string, body?: unknown) => Promise<T>;
  /** Optimistic counter changes, and the server's numbers when a guess has to be thrown away. */
  unread: (feedId: number, delta: number) => void;
  starred: (delta: number) => void;
  recount: () => Promise<void>;
  markReadOnOpen: () => boolean;
}

function query(s: Scope): URLSearchParams {
  const q = new URLSearchParams({ view: s.view });
  if (s.feedId != null) q.set('feed_id', String(s.feedId));
  if (s.folderId != null) q.set('folder_id', String(s.folderId));
  return q;
}

export function createEntries(io: EntriesIO) {
  const lists = latest();
  const details = latest();
  /** Per entry and field, the number of its latest change: an older failure must not undo a newer change. */
  const changes = new Map<string, number>();
  let changeSeq = 0;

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

    /** Load the first page of a scope; `keep` leaves the current list visible until the new one arrives. */
    async load(scope: Scope, keep = false): Promise<void> {
      const current = lists.begin();
      this.scope = scope;
      if (!keep) {
        this.items = [];
        this.next = this.newest = this.selectedId = null;
      }
      this.list = { is: keep && this.items.length ? 'reloading' : 'loading' };
      try {
        const page = await io.api<EntryPage>('GET', `/entries?${query(scope)}`);
        if (!current()) return;
        this.items = page.items;
        this.next = page.next_cursor;
        this.newest = page.newest_cursor;
        this.list = { is: 'ready' };
      } catch (error) {
        if (current()) this.list = { is: 'failed', error };
      }
    },

    async more(): Promise<void> {
      if (!this.next || (this.list.is !== 'ready' && this.list.is !== 'more-failed')) return;
      const current = lists.begin();
      const q = query(this.scope);
      q.set('cursor', this.next);
      this.list = { is: 'more' };
      try {
        const page = await io.api<EntryPage>('GET', `/entries?${q}`);
        if (!current()) return;
        const seen = new Set(this.items.map((e) => e.id));
        this.items.push(...page.items.filter((e) => !seen.has(e.id)));
        this.next = page.next_cursor;
        this.list = { is: 'ready' };
      } catch {
        if (current()) this.list = { is: 'more-failed' };
      }
    },

    find(id: number): EntrySummary | undefined {
      return this.items.find((e) => e.id === id);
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
      this.full = { is: 'idle' };
      this.showFull = true;
      try {
        const entry = await io.api<EntryDetail>('GET', `/entries/${id}`);
        if (!current()) return;
        this.detail = { is: 'ready', entry };
      } catch (error) {
        if (current()) this.detail = { is: 'failed', id, error };
        return;
      }
      // a failure to mark it read is not a failure to open it: the entry simply stays unread
      if (io.markReadOnOpen()) await this.setRead(id, true).catch(() => {});
    },

    close(): void {
      details.cancel();
      this.detail = { is: 'none' };
      this.full = { is: 'idle' };
    },

    /** The full-text button: fetch the article's own page, or switch between it and what the feed sent. */
    async toggleFull(): Promise<void> {
      const d = this.detail.is === 'ready' ? this.detail.entry : null;
      if (!d || this.full.is === 'fetching') return;
      if (d.full_html) {
        this.showFull = !this.showFull;
        return;
      }
      this.full = { is: 'fetching' };
      // the answer belongs to the entry that asked: after another one is opened it is dropped
      const mine = (): boolean => this.detailOf(d.id) != null && this.full.is === 'fetching';
      try {
        const full = await io.api<EntryDetail>('POST', `/entries/${d.id}/fulltext`);
        if (!mine()) return;
        this.detailOf(d.id)!.full_html = full.full_html;
        this.showFull = true;
        this.full = { is: 'idle' };
      } catch (error) {
        if (mine()) this.full = { is: 'failed', error };
      }
    },

    /**
     * Change `read` or `starred` at once and tell the server. If the server refuses, the change is taken back,
     * unless a newer change to the same field is already on its way, and the counters are read again.
     */
    async set(id: number, field: 'read' | 'starred', value: boolean): Promise<void> {
      const entry = this.find(id) ?? this.detailOf(id);
      if (!entry || entry[field] === value) return;
      const feedId = entry.feed_id;
      const apply = (v: boolean): void => {
        const item = this.find(id);
        if (item) item[field] = v;
        const open = this.detailOf(id);
        if (open) open[field] = v;
        if (field === 'read') io.unread(feedId, v ? -1 : 1);
        else io.starred(v ? 1 : -1);
      };
      const key = `${field}${id}`;
      const n = ++changeSeq;
      changes.set(key, n);
      apply(value);
      try {
        await io.api<void>('PATCH', `/entries/${id}`, { [field]: value });
      } catch (e) {
        if (changes.get(key) === n) apply(!value);
        void io.recount().catch(() => {});
        throw e;
      } finally {
        if (changes.get(key) === n) changes.delete(key);
      }
    },
    setRead(id: number, read: boolean): Promise<void> {
      return this.set(id, 'read', read);
    },
    setStarred(id: number, starred: boolean): Promise<void> {
      return this.set(id, 'starred', starred);
    },

    /** Everything in scope up to the newest entry seen; later arrivals stay unread. */
    async markAllRead(): Promise<number> {
      const s = this.scope;
      const body = { scope: { view: s.view, feed_id: s.feedId ?? null, folder_id: s.folderId ?? null }, before: this.newest };
      const { marked } = await io.api<{ marked: number }>('POST', '/entries/mark-read', body);
      for (const e of this.items) e.read = true;
      if (this.detail.is === 'ready') this.detail.entry.read = true;
      await io.recount();
      return marked;
    },
  };
}

export type Entries = ReturnType<typeof createEntries>;
