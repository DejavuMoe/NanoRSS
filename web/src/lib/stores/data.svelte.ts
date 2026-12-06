// Subscriptions, folders, unread counters and settings shared by all views.

import { api, sessionEpoch } from '../api/client';
import type { Counters, Feed, Folder, Proxy, Settings, SystemStatus } from '../api/types';
import { latest } from '../model/async.ts';
import { bucketFeeds, hasProblem } from '../model/feeds.ts';
import { createShared } from '../model/load.ts';
import { blocks, live, merged } from '../model/tombstones.ts';

/** The parts of the shared data; a view names the ones it needs (`failure`). */
export type Part = 'folders' | 'feeds' | 'counters' | 'settings' | 'proxies';
const PARTS: Part[] = ['folders', 'feeds', 'counters', 'settings', 'proxies'];

/** How often queued fetches are looked at, and for how long at most. */
const WATCH_EVERY = 2500;
const WATCH_MAX = 3 * 60_000;

class Data {
  folders = $state<Folder[]>([]);
  feeds = $state<Feed[]>([]);
  settings = $state<Settings | null>(null);
  proxies = $state<Proxy[]>([]);
  unread = $state(0);
  starred = $state(0);
  feedUnread = $state<Record<number, number>>({});
  folderUnread = $state<Record<number, number>>({});

  feedById = $derived(new Map(this.feeds.map((f) => [f.id, f])));
  folderById = $derived(new Map(this.folders.map((f) => [f.id, f])));
  #feedsByFolder = $derived(bucketFeeds(this.feeds));
  /** Feeds that failed their last fetch or were paused. */
  problems = $derived(this.feeds.filter(hasProblem));

  /** Which parts could not be read (and never were): see `createShared`. */
  #shared = $state(createShared<Part>());

  /** The error of the first of `parts` that could not be read, or null. */
  failure(parts: readonly Part[]): unknown {
    return this.#shared.failure(parts);
  }

  /** Read the given parts (all by default). Settles when each has answered; a part that failed is recorded, not thrown. */
  async loadAll(parts: readonly Part[] = PARTS): Promise<void> {
    const load: Record<Part, () => Promise<void>> = {
      folders: () => this.loadFolders(),
      feeds: () => this.loadFeeds(),
      counters: () => this.loadCounters(),
      settings: () => this.loadSettings(),
      proxies: () => this.loadProxies(),
    };
    await Promise.allSettled(parts.map((p) => load[p]()));
  }

  /** Signed out: what was read for that session is gone. */
  reset(): void {
    this.#shared.reset();
    this.#watch = 'idle';
    this.#gone.clear();
    this.feeds = [];
    this.folders = [];
    this.proxies = [];
    this.settings = null;
    this.unread = this.starred = 0;
    this.feedUnread = {};
    this.folderUnread = {};
  }

  async loadProxies(): Promise<void> {
    await this.#shared.run('proxies', () => api<Proxy[]>('GET', '/proxies'), (value) => (this.proxies = value));
  }

  // a method, so that the state is read afresh after an `await` (the compiler narrows a field read before it)
  #asked = (): boolean => this.#watch === 'again';

  /** Following queued fetches, and whether another watch was asked for meanwhile. */
  #watch: 'idle' | 'watching' | 'again' = 'idle';

  /**
   * Follow fetches the server runs on its own time (refresh all, a resumed feed, a new route, an import):
   * reload the subscriptions until none is queued, so each one turns to its result without a page reload.
   */
  watchFetches(): void {
    if (this.#watch !== 'idle') {
      this.#watch = 'again';
      return;
    }
    this.#watch = 'watching';
    const epoch = sessionEpoch;
    void (async () => {
      let asked = false;
      try {
        let until = Date.now() + WATCH_MAX;
        for (;;) {
          await new Promise((r) => setTimeout(r, WATCH_EVERY));
          if (epoch !== sessionEpoch) return;
          const again = this.#asked();
          if (again) until = Date.now() + WATCH_MAX;
          this.#watch = 'watching';
          const st = await api<SystemStatus>('GET', '/system/status');
          if (epoch !== sessionEpoch) return;
          await this.loadFeeds();
          if (epoch !== sessionEpoch) return;
          // a watch asked for while this round ran gets a round of its own, whatever the queue says
          const newer = this.#asked();
          if (!(again || newer || st.fetching + st.queued > 0)) break;
          if (!newer && Date.now() >= until) break;
        }
        if (epoch === sessionEpoch) await this.loadCounters();
      } catch {
        // signed out or offline: the next reload catches up
      } finally {
        if (epoch === sessionEpoch) {
          asked = this.#asked();
          this.#watch = 'idle';
        }
      }
      // asked for while the counters were read (or after the last round): it must not be lost to the `idle`
      if (asked && epoch === sessionEpoch) this.watchFetches();
    })();
  }

  /** Replace one feed in place (after an edit or a refresh). A late answer never brings back an unsubscribed feed. */
  putFeed(f: Feed): void {
    if (blocks(this.#gone, f)) return;
    const i = this.feeds.findIndex((x) => x.id === f.id);
    if (i >= 0) this.feeds[i] = f;
    else this.feeds.push(f);
  }

  /** Replace several feeds (a bulk change); an unsubscribed one stays gone. */
  putFeeds(updates: Feed[]): void {
    this.feeds = merged(this.feeds, updates, this.#gone);
  }

  /**
   * Feeds the server just created. One that took the id of an unsubscribed feed is told apart by its `created_at`
   * (see `tombstones.ts`); only a feed with the very same identity, which no answer can tell from the old one, is let in.
   */
  addFeeds(created: Feed[]): void {
    for (const f of created) if (blocks(this.#gone, f)) this.#gone.delete(f.id);
    this.putFeeds(created);
  }

  /** Unsubscribed feeds: gone from the list now, and from any list that was requested before they went. */
  #gone = new Map<number, number>();
  removeFeeds(feeds: readonly Feed[]): void {
    for (const f of feeds) this.#gone.set(f.id, f.created_at);
    this.feeds = live(this.feeds, this.#gone);
  }

  // Lists are reloaded from several places (a refresh, the fetch watcher, a dialog): the newest request wins.
  #feedLoads = latest();
  #counterLoads = latest();

  async loadFolders(): Promise<void> {
    await this.#shared.run('folders', () => api<Folder[]>('GET', '/folders'), (value) => (this.folders = value));
  }

  async loadFeeds(): Promise<void> {
    const current = this.#feedLoads.begin();
    await this.#shared.run('feeds', () => api<Feed[]>('GET', '/feeds'), (feeds) => {
      if (current()) this.feeds = live(feeds, this.#gone);
    });
  }

  async loadSettings(): Promise<void> {
    await this.#shared.run('settings', () => api<Settings>('GET', '/settings'), (value) => (this.settings = value));
  }

  async loadCounters(): Promise<void> {
    const current = this.#counterLoads.begin();
    await this.#shared.run('counters', () => api<Counters>('GET', '/counters'), (c) => {
      if (!current()) return;
      this.unread = c.unread;
      this.starred = c.starred;
      this.feedUnread = Object.fromEntries(c.feeds.map((f) => [f.id, f.unread]));
      this.folderUnread = Object.fromEntries(c.folders.map((f) => [f.id, f.unread]));
    });
  }

  feedsIn(folderId: number | null): Feed[] {
    return this.#feedsByFolder.get(folderId) ?? [];
  }

  /** Optimistic counter update when one entry changes read state. */
  adjustUnread(feedId: number, delta: number): void {
    this.unread = Math.max(0, this.unread + delta);
    this.feedUnread[feedId] = Math.max(0, (this.feedUnread[feedId] ?? 0) + delta);
    const folder = this.feedById.get(feedId)?.folder_id;
    if (folder != null) this.folderUnread[folder] = Math.max(0, (this.folderUnread[folder] ?? 0) + delta);
  }

  adjustStarred(delta: number): void {
    this.starred = Math.max(0, this.starred + delta);
  }
}

export const data = new Data();
