// Entry list of the current reader scope: cursor paging, selection, the
// open entry, and optimistic read/star updates with rollback.

import { api } from '../api/client';
import type { EntryDetail, EntryPage, EntrySummary, View } from '../api/types';
import { errorText } from '../errors';
import { data } from './data.svelte';

export interface Scope {
  view: View;
  feedId?: number;
  folderId?: number;
}

function scopeQuery(s: Scope): URLSearchParams {
  const q = new URLSearchParams({ view: s.view });
  if (s.feedId != null) q.set('feed_id', String(s.feedId));
  if (s.folderId != null) q.set('folder_id', String(s.folderId));
  return q;
}

class Entries {
  scope = $state<Scope>({ view: 'unread' });
  items = $state<EntrySummary[]>([]);
  next = $state<string | null>(null);
  /** Newest position seen when the list was loaded (for "mark all read"). */
  newest = $state<string | null>(null);
  loading = $state(false);
  error = $state<string | null>(null);
  /** The next page failed to load; the list stays and its end offers a retry. */
  moreError = $state(false);
  /** Keyboard / highlight position. */
  selectedId = $state<number | null>(null);
  detail = $state<EntryDetail | null>(null);
  detailError = $state<string | null>(null);
  /** Full text of the open entry: shown instead of the feed's content, being fetched, or why it failed. */
  showFull = $state(true);
  fullBusy = $state(false);
  fullError = $state<string | null>(null);

  private generation = 0;

  /** Load the first page of a scope; `keep` leaves the current list visible until the new one arrives. */
  async load(scope: Scope, keep = false): Promise<void> {
    const gen = ++this.generation;
    this.scope = scope;
    if (!keep) {
      this.items = [];
      this.next = null;
      this.newest = null;
      this.selectedId = null;
    }
    this.error = null;
    this.moreError = false;
    this.loading = true;
    try {
      const page = await api<EntryPage>('GET', `/entries?${scopeQuery(scope)}`);
      if (gen !== this.generation) return;
      this.items = page.items;
      this.next = page.next_cursor;
      this.newest = page.newest_cursor;
    } catch (e) {
      if (gen === this.generation) this.error = errorText(e);
    } finally {
      if (gen === this.generation) this.loading = false;
    }
  }

  async more(): Promise<void> {
    if (!this.next || this.loading) return;
    const gen = this.generation;
    const q = scopeQuery(this.scope);
    q.set('cursor', this.next);
    this.loading = true;
    this.moreError = false;
    try {
      const page = await api<EntryPage>('GET', `/entries?${q}`);
      if (gen !== this.generation) return;
      const seen = new Set(this.items.map((e) => e.id));
      this.items.push(...page.items.filter((e) => !seen.has(e.id)));
      this.next = page.next_cursor;
    } catch {
      if (gen === this.generation) this.moreError = true;
    } finally {
      if (gen === this.generation) this.loading = false;
    }
  }

  find(id: number): EntrySummary | undefined {
    return this.items.find((e) => e.id === id);
  }

  /** Load the full entry; marks it read when the setting says so. */
  async open(id: number): Promise<void> {
    this.selectedId = id;
    if (this.detail?.id === id) return;
    this.detailError = null;
    this.fullError = null;
    this.showFull = true;
    try {
      const detail = await api<EntryDetail>('GET', `/entries/${id}`);
      if (this.selectedId !== id) return;
      this.detail = detail;
      if (!detail.read && (data.settings?.mark_read_on_open ?? true)) await this.setRead(id, true);
    } catch (e) {
      this.detailError = errorText(e);
    }
  }

  close(): void {
    this.detail = null;
    this.detailError = null;
    this.fullError = null;
  }

  /** The full-text button: fetch the article's own page, or switch between it and what the feed sent. */
  async toggleFull(): Promise<void> {
    const d = this.detail;
    if (!d || this.fullBusy) return;
    if (d.full_html) {
      this.showFull = !this.showFull;
      return;
    }
    this.fullBusy = true;
    this.fullError = null;
    try {
      const full = await api<EntryDetail>('POST', `/entries/${d.id}/fulltext`);
      if (this.detail?.id === d.id) {
        this.detail.full_html = full.full_html;
        this.showFull = true;
      }
    } catch (e) {
      if (this.detail?.id === d.id) this.fullError = errorText(e);
    } finally {
      this.fullBusy = false;
    }
  }

  private patchLocal(id: number, change: Partial<EntrySummary>): void {
    const item = this.find(id);
    if (item) Object.assign(item, change);
    if (this.detail?.id === id) Object.assign(this.detail, change);
  }

  async setRead(id: number, read: boolean): Promise<void> {
    const entry = this.find(id) ?? (this.detail?.id === id ? this.detail : undefined);
    if (!entry || entry.read === read) return;
    const feedId = entry.feed_id;
    this.patchLocal(id, { read });
    data.adjustUnread(feedId, read ? -1 : 1);
    try {
      await api<void>('PATCH', `/entries/${id}`, { read });
    } catch (e) {
      this.patchLocal(id, { read: !read });
      data.adjustUnread(feedId, read ? 1 : -1);
      throw e;
    }
  }

  async setStarred(id: number, starred: boolean): Promise<void> {
    const entry = this.find(id) ?? (this.detail?.id === id ? this.detail : undefined);
    if (!entry || entry.starred === starred) return;
    this.patchLocal(id, { starred });
    data.adjustStarred(starred ? 1 : -1);
    try {
      await api<void>('PATCH', `/entries/${id}`, { starred });
    } catch (e) {
      this.patchLocal(id, { starred: !starred });
      data.adjustStarred(starred ? -1 : 1);
      throw e;
    }
  }

  /** Everything in scope up to the newest entry seen; later arrivals stay unread. */
  async markAllRead(): Promise<number> {
    const s = this.scope;
    const body = {
      scope: { view: s.view, feed_id: s.feedId ?? null, folder_id: s.folderId ?? null },
      before: this.newest,
    };
    const { marked } = await api<{ marked: number }>('POST', '/entries/mark-read', body);
    for (const e of this.items) e.read = true;
    if (this.detail) this.detail.read = true;
    await data.loadCounters();
    return marked;
  }

  /** Neighbour of the selection (`+1` = older). */
  neighbour(step: 1 | -1): EntrySummary | undefined {
    if (this.items.length === 0) return undefined;
    const i = this.items.findIndex((e) => e.id === this.selectedId);
    if (i === -1) return step === 1 ? this.items[0] : undefined;
    return this.items[i + step];
  }
}

export const entries = new Entries();
