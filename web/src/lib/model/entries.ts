// The reader's entry list, the open entry and its full text, as explicit states. Pure: no runes, no DOM, and
// everything it needs from outside comes through `EntriesIO`, so the transitions run under `node --test`.
// The store (../stores/entries.svelte.ts) wraps the object in $state; errors are kept as thrown and worded by
// the view (errorText), so they follow the interface language.

import type { EntryDetail, EntryPage, EntrySummary, Translated, Translation, View } from '../api/types';
import { learn, nextPart, type Geometry, type Next, type Pace } from './ahead.ts';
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

/** The other parts of a translation that has started, one request at a time. */
export interface PartsState {
  /** on its way */
  busy: number | null;
  /** `busy` waits this many seconds before it is asked for again (the service is rate limited) */
  wait: number | null;
  /** the reader asked for all that is left */
  all: boolean;
  /** the part after the one just started with: it does not wait for the reader to come near */
  lead: number | null;
  /** parts the service could not translate; the others go on */
  failed: Record<number, unknown>;
  /** the service itself failed (a key, a quota, the network): nothing more is asked for until the reader does */
  stopped: { idx: number; error: unknown } | null;
}
const noParts = (): PartsState => ({ busy: null, wait: null, all: false, lead: null, failed: {}, stopped: null });

/** The answer was no use for this part, whatever the others do. */
const ABOUT_ONE_PART = new Set(['translation_refused', 'translation_mismatch', 'translation_truncated', 'translation_too_long']);
/** Longest wait a rate limit may ask for before it counts as a failure (s). */
const MAX_WAIT = 30;
/** Between two looks at an entry the server is still translating (s). */
const BUSY_WAIT = 2;
/** The server gives up a request after three minutes: longer than that nothing is on its way. */
const BUSY_TRIES = 100;
const codeOf = (e: unknown): string | undefined => (e as { code?: string } | null)?.code;

export interface EntriesIO {
  api: <T>(method: 'GET' | 'POST' | 'PATCH', path: string, body?: unknown) => Promise<T>;
  /** Optimistic counter changes, and the server's numbers when a guess has to be thrown away. */
  unread: (feedId: number, delta: number) => void;
  starred: (delta: number) => void;
  recount: () => Promise<void>;
  markReadOnOpen: () => boolean;
  /** Resolves after this many seconds. */
  sleep: (seconds: number) => Promise<void>;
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
  const parting = latest();
  /** How long the service takes for a character, as far as this session knows. */
  let msPerChar: number | null = null;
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
    parts: noParts(),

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
      this.dropParts();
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
      this.dropParts();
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

    /** Forget what is known about the parts on their way: their answers are kept by the server, not shown here. */
    dropParts(): void {
      parting.cancel();
      this.parts = noParts();
    },

    /**
     * The translate button: translate what is shown, or switch between a kept translation and the original (no
     * request). `again`: ask for a new one even if the kept one still fits (it is stale, or by another model).
     * `at`: where in the body the reader is, 0 to 1; only the title and the part there are waited for.
     */
    async toggleTranslation(again = false, at = 0): Promise<boolean> {
      const d = this.detail.is === 'ready' ? this.detail.entry : null;
      if (!d || this.tr.is === 'translating') return false;
      // incomplete and outdated, there is nothing of it to show: a new one starts
      const kept = this.translationOf(d);
      if (!again && kept && (kept.parts.length || !kept.pending)) {
        this.showTr = !this.showTr;
        this.tr = { is: 'idle' };
        // the original is read now: what is on its way is kept, nothing more is asked for
        this.parts.all = false;
        if (!this.showTr && this.parts.wait != null) this.dropParts();
        return true;
      }
      this.tr = { is: 'translating' };
      this.dropParts();
      const mine = translating.begin();
      const body = { body: this.shownBody(d), force: again, at };
      for (let tries = 0; ; tries++) {
        try {
          const { part: _, elapsed_ms, ...got } = await io.api<Translated>('POST', `/entries/${d.id}/translation`, body);
          if (!mine()) return false;
          d.translation = got;
          const item = this.find(d.id);
          if (item) item.title_translated = got.title;
          this.showTr = true;
          this.tr = { is: 'idle' };
          // it was translated just now: the reader starts here and goes on to the next part
          const here = elapsed_ms == null ? -1 : got.parts.findIndex((p) => p.translated);
          this.parts.lead = here < 0 ? null : here + 1;
          return true;
        } catch (error) {
          if (!mine()) return false;
          // a request of an earlier visit is still running: its answer, or a turn, is a moment away
          if (codeOf(error) === 'busy' && tries < BUSY_TRIES) {
            await io.sleep(BUSY_WAIT);
            if (!mine()) return false;
            continue;
          }
          this.tr = { is: 'failed', error };
          return true;
        }
      }
    },

    /** The part to ask for now, if any (see `nextPart`); all that is left, in order, once the reader asked for that. */
    partToAsk(geo: Geometry, pace: Pace, now: number, hidden: boolean): Next | null {
      const t = this.showTr ? this.translationOf(this.detail.is === 'ready' ? this.detail.entry : null) : null;
      const p = this.parts;
      if (!t?.pending || !t.parts.length || p.busy != null || p.stopped || this.tr.is === 'translating') return null;
      const skip = (i: number): boolean => i in p.failed;
      if (p.all) {
        const idx = t.parts.findIndex((x, i) => !x.translated && !skip(i));
        return idx < 0 ? null : { idx, ahead: false };
      }
      return hidden ? null : nextPart(t.parts, geo, pace, now, msPerChar, p.lead, skip);
    },

    /** Translate one part. `ahead`: nobody is waiting for it, so it gives way to other requests. */
    async translatePart({ idx, ahead }: Next): Promise<void> {
      const d = this.detail.is === 'ready' ? this.detail.entry : null;
      const t = this.translationOf(d);
      const piece = t?.parts[idx];
      if (!d || !t || !piece || piece.translated || this.parts.busy != null) return;
      const mine = parting.begin();
      this.parts.busy = idx;
      this.parts.stopped = null;
      delete this.parts.failed[idx];
      let limited = false;
      for (let tries = 0; ; tries++) {
        try {
          const got = await io.api<Translated>('POST', `/entries/${d.id}/translation`, { body: t.body, part: idx, ahead });
          if (got.elapsed_ms != null) msPerChar = learn(msPerChar, got.elapsed_ms, piece.chars);
          if (!mine()) return;
          const { part, elapsed_ms: _, parts, ...meta } = got;
          // in place: the parts on screen stay as they are. Without `part`, it was completed elsewhere: the whole
          Object.assign(t, meta);
          if (part) t.parts[part.idx] = { html: part.html, translated: true, chars: 0 };
          else t.parts = parts;
          this.parts.busy = null;
          if (this.parts.lead === idx) this.parts.lead = null;
          if (!t.pending) this.parts.all = false;
          return;
        } catch (error) {
          if (!mine()) return;
          const code = codeOf(error);
          if (code === 'busy' && tries < BUSY_TRIES) {
            await io.sleep(BUSY_WAIT);
            if (!mine()) return;
            // the reader may be elsewhere by now: what to ask for is decided again
            if (!ahead) continue;
            this.parts.busy = null;
            return;
          }
          const wait = (error as { retryAfter?: number | null }).retryAfter;
          if (code === 'translation_rate_limited' && !limited && wait && wait <= MAX_WAIT) {
            limited = true;
            for (let left = Math.ceil(wait); left > 0; left--) {
              this.parts.wait = left;
              await io.sleep(1);
              if (!mine()) return;
            }
            this.parts.wait = null;
            continue;
          }
          this.parts.busy = null;
          if (code === 'stale') return this.renewTranslation(d);
          if (code && ABOUT_ONE_PART.has(code)) {
            this.parts.failed[idx] = error;
            if (t.parts.every((p, i) => p.translated || i in this.parts.failed)) this.parts.all = false;
          } else {
            this.parts.stopped = { idx, error };
            this.parts.all = false;
          }
          return;
        }
      }
    },

    /** Try a part again: after a failure, or without waiting out a rate limit. */
    retryPart(idx: number): Promise<void> {
      if (this.parts.wait != null) {
        parting.cancel();
        this.parts.busy = this.parts.wait = null;
      }
      return this.translatePart({ idx, ahead: false });
    },

    /** "Translate the rest", and its Pause. Parts that failed before get another try. */
    translateRest(on: boolean): void {
      this.parts.all = on;
      if (on) {
        this.parts.failed = {};
        this.parts.stopped = null;
      }
    },

    /** The article changed under its translation: show it as the server has it now (with the notice that says so). */
    async renewTranslation(d: EntryDetail): Promise<void> {
      const mine = parting.begin();
      this.parts.all = false;
      try {
        const now = await io.api<EntryDetail>('GET', `/entries/${d.id}`);
        if (!mine()) return;
        d.translation = now.translation;
        d.title = now.title;
        d.content_html = now.content_html;
        d.full_html = now.full_html;
        this.dropParts();
      } catch (error) {
        const idx = this.translationOf(d)?.parts.findIndex((p) => !p.translated) ?? -1;
        if (mine()) this.parts.stopped = { idx, error };
      }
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
