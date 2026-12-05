// Subscriptions, folders, unread counters and settings shared by all views.

import { api, sessionEpoch } from '../api/client';
import type { Counters, Feed, Folder, Proxy, Settings, SystemStatus } from '../api/types';
import { latest } from '../model/async.ts';
import { bucketFeeds, hasProblem } from '../model/feeds.ts';
import { createShared } from '../model/load.ts';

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
    this.#watch = 0;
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

  /** 0: idle, 1: following queued fetches, 2: asked again meanwhile. */
  #watch = 0;

  /**
   * Follow fetches the server runs on its own time (refresh all, a resumed feed, a new route, an import):
   * reload the subscriptions until none is queued, so each one turns to its result without a page reload.
   */
  watchFetches(): void {
    if (this.#watch) {
      this.#watch = 2;
      return;
    }
    this.#watch = 1;
    const epoch = sessionEpoch;
    void (async () => {
      try {
        let until = Date.now() + WATCH_MAX;
        for (let busy = true; busy && Date.now() < until; ) {
          await new Promise((r) => setTimeout(r, WATCH_EVERY));
          if (epoch !== sessionEpoch) return;
          if (this.#watch === 2) until = Date.now() + WATCH_MAX;
          const again = this.#watch === 2;
          this.#watch = 1;
          const st = await api<SystemStatus>('GET', '/system/status');
          if (epoch !== sessionEpoch) return;
          await this.loadFeeds();
          busy = again || st.fetching + st.queued > 0;
        }
        if (epoch === sessionEpoch) await this.loadCounters();
      } catch {
        // signed out or offline: the next reload catches up
      } finally {
        if (epoch === sessionEpoch) this.#watch = 0;
      }
    })();
  }

  /** Replace one feed in place (after an edit or a refresh). */
  putFeed(f: Feed): void {
    const i = this.feeds.findIndex((x) => x.id === f.id);
    if (i >= 0) this.feeds[i] = f;
    else this.feeds.push(f);
  }

  putFeeds(updates: Feed[]): void {
    const byId = new Map(this.feeds.map((f) => [f.id, f]));
    for (const feed of updates) byId.set(feed.id, feed);
    this.feeds = [...byId.values()];
  }

  /** Unsubscribed feeds: gone from the list now, and from any list that was requested before they went. */
  #gone = new Set<number>();
  removeFeeds(ids: number[]): void {
    for (const id of ids) this.#gone.add(id);
    this.feeds = this.feeds.filter((f) => !this.#gone.has(f.id));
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
      if (current()) this.feeds = feeds.filter((f) => !this.#gone.has(f.id));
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
