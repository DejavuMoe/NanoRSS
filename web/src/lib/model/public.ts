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
  | 'zh_convert'
  | 'translate_page'
  | 'translate_feeds'
  | 'translate_fields'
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
  zh_convert: 'off',
  translate_page: 'off',
  translate_feeds: 'off',
  translate_fields: 'both',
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
    zh_convert: c.zh_convert,
    translate_page: c.translate_page,
    translate_feeds: c.translate_feeds,
    translate_fields: c.translate_fields,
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

const sameSet = (a: readonly number[], b: readonly number[]): boolean => {
  if (a.length !== b.length) return false;
  const s = new Set(a);
  return b.every((x) => s.has(x));
};

/**
 * Apply a completed save onto the public page form without clobbering fields the user edited while the save was in
 * flight: fields untouched since `sent` take `saved`, fields edited meanwhile keep `current`.
 */
export function mergePublic(current: PublicForm, sent: PublicForm, saved: PublicForm): PublicForm {
  return {
    enabled: current.enabled === sent.enabled ? saved.enabled : current.enabled,
    slug: current.slug === sent.slug ? saved.slug : current.slug,
    title: current.title === sent.title ? saved.title : current.title,
    description: current.description === sent.description ? saved.description : current.description,
    show_content: current.show_content === sent.show_content ? saved.show_content : current.show_content,
    max_items: current.max_items === sent.max_items ? saved.max_items : current.max_items,
    hide_source_urls: current.hide_source_urls === sent.hide_source_urls ? saved.hide_source_urls : current.hide_source_urls,
    noindex: current.noindex === sent.noindex ? saved.noindex : current.noindex,
    publish_opml: current.publish_opml === sent.publish_opml ? saved.publish_opml : current.publish_opml,
    publish_feeds: current.publish_feeds === sent.publish_feeds ? saved.publish_feeds : current.publish_feeds,
    zh_convert: current.zh_convert === sent.zh_convert ? saved.zh_convert : current.zh_convert,
    translate_page: current.translate_page === sent.translate_page ? saved.translate_page : current.translate_page,
    translate_feeds: current.translate_feeds === sent.translate_feeds ? saved.translate_feeds : current.translate_feeds,
    translate_fields: current.translate_fields === sent.translate_fields ? saved.translate_fields : current.translate_fields,
    feed_ids: sameSet(current.feed_ids, sent.feed_ids) ? [...saved.feed_ids] : [...current.feed_ids],
    folder_ids: sameSet(current.folder_ids, sent.folder_ids) ? [...saved.folder_ids] : [...current.folder_ids],
  };
}
