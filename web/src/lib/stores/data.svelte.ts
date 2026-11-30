// Subscriptions, folders, unread counters and settings shared by all views.

import { api } from '../api/client';
import type { Counters, Feed, Folder, Proxy, Settings } from '../api/types';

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
  /** Feeds that failed their last fetch or were paused. */
  problems = $derived(this.feeds.filter((f) => !f.enabled || f.error_count > 0));

  async loadAll(): Promise<void> {
    await Promise.all([this.loadFolders(), this.loadFeeds(), this.loadCounters(), this.loadSettings(), this.loadProxies()]);
  }

  async loadProxies(): Promise<void> {
    this.proxies = await api<Proxy[]>('GET', '/proxies');
  }

  /** Replace one feed in place (after an edit or a refresh). */
  putFeed(f: Feed): void {
    const i = this.feeds.findIndex((x) => x.id === f.id);
    if (i >= 0) this.feeds[i] = f;
    else this.feeds.push(f);
  }

  async loadFolders(): Promise<void> {
    this.folders = await api<Folder[]>('GET', '/folders');
  }

  async loadFeeds(): Promise<void> {
    this.feeds = await api<Feed[]>('GET', '/feeds');
  }

  async loadSettings(): Promise<void> {
    this.settings = await api<Settings>('GET', '/settings');
  }

  async loadCounters(): Promise<void> {
    const c = await api<Counters>('GET', '/counters');
    this.unread = c.unread;
    this.starred = c.starred;
    this.feedUnread = Object.fromEntries(c.feeds.map((f) => [f.id, f.unread]));
    this.folderUnread = Object.fromEntries(c.folders.map((f) => [f.id, f.unread]));
  }

  feedsIn(folderId: number | null): Feed[] {
    return this.feeds.filter((f) => f.folder_id === folderId);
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
