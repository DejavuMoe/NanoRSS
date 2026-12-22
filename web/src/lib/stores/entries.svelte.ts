// The reader's entries as reactive state. The states and transitions are in ../model/entries.ts.

import { api } from '../api/client';
import { createEntries } from '../model/entries.ts';
import { data } from './data.svelte';

export type { Scope } from '../model/entries.ts';

export const entries = $state(
  createEntries({
    api,
    unread: (feedId, delta) => data.adjustUnread(feedId, delta),
    starred: (delta) => data.adjustStarred(delta),
    recount: () => data.loadCounters(),
    markReadOnOpen: () => data.settings?.mark_read_on_open ?? true,
    sleep: (seconds) => new Promise((done) => setTimeout(done, seconds * 1000)),
    folderOf: (feedId) => data.feedById.get(feedId)?.folder_id,
  }),
);
