// Subscriptions, folders, unread counters and settings shared by all views.

import { api, sessionEpoch } from '../api/client';
import type { Counters, Feed, Folder, Proxy, Settings, SystemStatus } from '../api/types';
import { bucketFeeds, hasProblem } from '../model/feeds.ts';
import { createShared } from '../model/load.ts';
import { withoutFeeds } from '../model/public.ts';
import { blocks, bury, live, merged } from '../model/tombstones.ts';
import { createWatch } from '../model/watch.ts';
import { drafts } from './drafts.svelte';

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
    this.#watch.reset();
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

  /** Following the fetches the server runs on its own time: idle, watching, or asked again meanwhile (model/watch.ts). */
  #watch = createWatch(
    {
      sleep: (ms) => new Promise((r) => setTimeout(r, ms)),
      status: () => api<SystemStatus>('GET', '/system/status'),
      reload: () => this.loadFeeds(),
      done: () => this.loadCounters(),
      now: () => Date.now(),
      session: () => sessionEpoch,
    },
    WATCH_EVERY,
    WATCH_MAX,
  );

  /**
   * Follow fetches the server runs on its own time (refresh all, a resumed feed, a new route, an import):
   * reload the subscriptions until none is queued, so each one turns to its result without a page reload.
   */
  watchFetches(): void {
    this.#watch.start();
  }

  /** Unsubscribed feeds: gone from the list now, and from any list that was requested before they went (model/tombstones.ts). */
  #gone = new Map<number, number>();

  /** Replace one feed in place (after an edit or a refresh). A late answer never brings back an unsubscribed feed. */
  putFeed(f: Feed): void {
    if (blocks(this.#gone, f)) return;
    const i = this.feeds.findIndex((x) => x.id === f.id);
    if (i >= 0) this.feeds[i] = f;
    else this.feeds.push(f);
  }

  /** Replace several feeds (a bulk change); an unsubscribed one stays gone and never replaces a new one under its id. */
  putFeeds(updates: Feed[]): void {
    this.feeds = merged(this.feeds, updates, this.#gone);
  }

  /**
   * Feeds this page just subscribed (added, subscribed again). The server reuses the id of the newest feed once it is
   * gone: these are new whatever went under their ids before, even within the same second.
   */
  addFeeds(list: Feed[]): void {
    for (const f of list) this.#gone.delete(f.id);
    this.putFeeds(list);
  }
  addFeed(f: Feed): void {
    this.addFeeds([f]);
  }

  /** A list newer than every unsubscribe is coming (after an import): nothing in it is to be dropped. */
  clearGone(): void {
    this.#gone.clear();
  }

  removeFeeds(feeds: readonly Feed[]): void {
    bury(this.#gone, feeds);
    this.feeds = live(this.feeds, this.#gone);
    // an unsaved public page form forgets them: their ids may be handed out again
    drafts.revise('public', (f) => withoutFeeds(f, feeds.map((x) => x.id)));
  }

  // Lists are reloaded from several places (a refresh, the fetch watcher, a dialog): the newest request of each
  // part wins, and an older answer or failure changes nothing (createShared).
  async loadFolders(): Promise<void> {
    await this.#shared.run('folders', () => api<Folder[]>('GET', '/folders'), (value) => (this.folders = value));
  }

  async loadFeeds(): Promise<void> {
    await this.#shared.run('feeds', () => api<Feed[]>('GET', '/feeds'), (feeds) => (this.feeds = live(feeds, this.#gone)));
  }

  async loadSettings(): Promise<void> {
    await this.#shared.run('settings', () => api<Settings>('GET', '/settings'), (value) => (this.settings = value));
  }

  async loadCounters(): Promise<void> {
    await this.#shared.run('counters', () => api<Counters>('GET', '/counters'), (c) => {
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
