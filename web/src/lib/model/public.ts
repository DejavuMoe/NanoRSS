// The public page's form: what the owner edits, and what counts as a change to it.

import type { Collection } from '../api/types';
import { known } from './drafts.ts';

export type PublicForm = Pick<
  Collection,
  | 'enabled'
  | 'slug'
  | 'title'
  | 'description'
  | 'show_content'
  | 'max_items'
  | 'hide_source_urls'
  | 'noindex'
  | 'publish_opml'
  | 'publish_feeds'
  | 'feed_ids'
  | 'folder_ids'
>;

/** Before anything was published. */
export const NEW_PAGE: PublicForm = {
  enabled: false,
  slug: '',
  title: '',
  description: '',
  show_content: 'summary',
  max_items: 50,
  hide_source_urls: true,
  noindex: true,
  publish_opml: false,
  publish_feeds: true,
  feed_ids: [],
  folder_ids: [],
};

/** A form of its own: ticking a feed in it does not change what it was made from. */
export function publicForm(c: PublicForm): PublicForm {
  return {
    enabled: c.enabled,
    slug: c.slug,
    title: c.title,
    description: c.description ?? '',
    show_content: c.show_content,
    max_items: c.max_items,
    hide_source_urls: c.hide_source_urls,
    noindex: c.noindex,
    publish_opml: c.publish_opml,
    publish_feeds: c.publish_feeds,
    feed_ids: [...c.feed_ids],
    folder_ids: [...c.folder_ids],
  };
}

/** Which feeds and folders are ticked matters, not the order they were ticked in. */
export function samePage(a: PublicForm, b: PublicForm): boolean {
  const key = (f: PublicForm): string => JSON.stringify({ ...f, feed_ids: [...f.feed_ids].sort(), folder_ids: [...f.folder_ids].sort() });
  return key(a) === key(b);
}

/** A form that waited unsaved, on screen again: without the feeds and folders that were deleted meanwhile. */
export function revivedPage(kept: PublicForm, feeds: { id: number }[], folders: { id: number }[]): PublicForm {
  return { ...kept, feed_ids: known(kept.feed_ids, feeds), folder_ids: known(kept.folder_ids, folders) };
}

/** The form without a folder that was deleted. */
export const withoutFolder = (f: PublicForm, id: number): PublicForm => ({ ...f, folder_ids: f.folder_ids.filter((x) => x !== id) });

/** The form without feeds that were unsubscribed. */
export const withoutFeeds = (f: PublicForm, ids: readonly number[]): PublicForm => ({ ...f, feed_ids: f.feed_ids.filter((x) => !ids.includes(x)) });
