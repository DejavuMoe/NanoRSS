<script lang="ts">
  import { untrack } from 'svelte';
  import EntryList from '../components/EntryList.svelte';
  import EntryView from '../components/EntryView.svelte';
  import Help from '../components/Help.svelte';
  import Sidebar from '../components/Sidebar.svelte';
  import { errorMessage } from '../lib/api/client';
  import type { View } from '../lib/api/types';
  import { shortcuts, type Action } from '../lib/keyboard';
  import { match, router } from '../lib/router.svelte';
  import { data } from '../lib/stores/data.svelte';
  import { entries, type Scope } from '../lib/stores/entries.svelte';

  let navOpen = $state(false);
  let showHelp = $state(false);
  let confirming = $state(false);
  let flash = $state<string | null>(null);

  const scope = $derived.by((): Scope | null => {
    const path = router.path;
    if (path === '/unread' || path === '/all' || path === '/starred') return { view: path.slice(1) as View };
    const v: View = router.query.get('view') === 'all' ? 'all' : 'unread';
    const feed = match('/feed/:id', path);
    if (feed) return { view: v, feedId: Number(feed.id) };
    const folder = match('/folder/:id', path);
    if (folder) return { view: v, folderId: Number(folder.id) };
    return null;
  });
  const scopeKey = $derived(scope ? JSON.stringify(scope) : '');
  const entryId = $derived(Number(router.query.get('entry')) || null);

  const title = $derived.by(() => {
    const s = scope;
    if (!s) return '';
    if (s.feedId != null) return data.feedById.get(s.feedId)?.title ?? '订阅';
    if (s.folderId != null) return data.folderById.get(s.folderId)?.name ?? '文件夹';
    return { unread: '未读', all: '全部', starred: '星标' }[s.view];
  });

  $effect(() => {
    if (!scopeKey) {
      untrack(() => router.navigate('/unread', { replace: true }));
      return;
    }
    const s = JSON.parse(scopeKey) as Scope;
    untrack(() => {
      confirming = false;
      void entries.load(s);
    });
  });

  $effect(() => {
    const id = entryId;
    untrack(() => (id ? void entries.open(id) : entries.close()));
  });

  function href(params: Record<string, string | null>): string {
    const q = router.query;
    for (const [k, v] of Object.entries(params)) {
      if (v == null) q.delete(k);
      else q.set(k, v);
    }
    const s = q.toString();
    return s ? `${router.path}?${s}` : router.path;
  }

  const entryHref = (id: number): string => href({ entry: String(id) });
  const viewHref = $derived(
    scope && (scope.feedId != null || scope.folderId != null)
      ? (view: View): string => href({ view: view === 'unread' ? null : view, entry: null })
      : undefined,
  );

  function openEntry(id: number): void {
    router.navigate(entryHref(id));
  }

  function closeEntry(): void {
    if (entryId) router.navigate(href({ entry: null }));
  }

  async function reload(): Promise<void> {
    if (scope) await Promise.all([entries.load(scope), data.loadCounters()]);
  }

  async function attempt(fn: () => Promise<unknown>): Promise<void> {
    try {
      await fn();
    } catch (e) {
      flash = errorMessage(e);
    }
  }

  function current(): number | null {
    return entries.detail?.id ?? entries.selectedId;
  }

  function act(a: Action): void {
    const id = current();
    const entry = id != null ? (entries.find(id) ?? entries.detail) : null;
    switch (a) {
      case 'next':
      case 'prev': {
        const n = entries.neighbour(a === 'next' ? 1 : -1);
        if (n) openEntry(n.id);
        else if (a === 'next' && entries.next) void entries.more();
        break;
      }
      case 'select-next':
      case 'select-prev': {
        const n = entries.neighbour(a === 'select-next' ? 1 : -1);
        if (n) entries.selectedId = n.id;
        break;
      }
      case 'open':
        if (entries.selectedId != null) openEntry(entries.selectedId);
        break;
      case 'open-original':
        if (entry?.url) window.open(entry.url, '_blank', 'noopener,noreferrer');
        break;
      case 'toggle-read':
        if (entry) void attempt(() => entries.setRead(entry.id, !entry.read));
        break;
      case 'toggle-star':
        if (entry) void attempt(() => entries.setStarred(entry.id, !entry.starred));
        break;
      case 'mark-all-read':
        if (scope?.view === 'starred') break;
        if (confirming) {
          confirming = false;
          void attempt(() => entries.markAllRead());
        } else confirming = true;
        break;
      case 'reload':
        void attempt(reload);
        break;
      case 'go-unread':
      case 'go-all':
      case 'go-starred':
        router.navigate({ 'go-unread': '/unread', 'go-all': '/all', 'go-starred': '/starred' }[a]);
        break;
      case 'help':
        showHelp = !showHelp;
        break;
      case 'close':
        if (showHelp) showHelp = false;
        else if (confirming) confirming = false;
        else if (navOpen) navOpen = false;
        else closeEntry();
        break;
    }
  }

  $effect(() => shortcuts(() => data.settings?.keyboard_shortcuts ?? true, act));

  $effect(() => {
    if (!flash) return;
    const t = setTimeout(() => (flash = null), 5000);
    return () => clearTimeout(t);
  });
</script>

<div class="reader" class:has-entry={entryId != null} class:nav-open={navOpen}>
  <div class="col nav">
    <Sidebar onnavigate={() => (navOpen = false)} />
  </div>
  {#if navOpen}
    <button class="scrim" aria-label="关闭导航" onclick={() => (navOpen = false)}></button>
  {/if}
  <div class="col entries">
    <EntryList {title} {entryHref} {viewHref} onreload={() => attempt(reload)} onmenu={() => (navOpen = true)} bind:confirming />
  </div>
  <div class="col article">
    <EntryView onclose={closeEntry} />
  </div>
</div>

{#if flash}<p class="toast banner error" role="alert">{flash}</p>{/if}
{#if showHelp}<Help onclose={() => (showHelp = false)} />{/if}

<style>
  .reader {
    display: grid;
    grid-template-columns: 15rem minmax(18rem, 26rem) 1fr;
    height: 100dvh;
  }
  .col {
    min-width: 0;
    height: 100dvh;
    overflow: hidden;
  }
  .nav {
    background: var(--surface);
    border-right: 1px solid var(--border);
  }
  .entries {
    border-right: 1px solid var(--border);
  }
  .scrim {
    display: none;
  }
  .toast {
    position: fixed;
    bottom: 1rem;
    left: 50%;
    transform: translateX(-50%);
    z-index: 30;
  }

  /* Two columns: the sidebar becomes a drawer. */
  @media (max-width: 1023px) {
    .reader {
      grid-template-columns: minmax(16rem, 22rem) 1fr;
    }
    .nav {
      position: fixed;
      inset: 0 auto 0 0;
      width: 16rem;
      z-index: 20;
      transform: translateX(-100%);
      transition: transform 0.15s ease-out;
    }
    .nav-open .nav {
      transform: none;
    }
    .scrim {
      display: block;
      position: fixed;
      inset: 0;
      z-index: 10;
      border: 0;
      background: rgb(0 0 0 / 0.35);
    }
  }

  /* One column: list, or the open entry. */
  @media (max-width: 767px) {
    .reader {
      grid-template-columns: 1fr;
    }
    .entries {
      border-right: 0;
    }
    .article {
      display: none;
    }
    .has-entry .article {
      display: block;
    }
    .has-entry .entries {
      display: none;
    }
  }
</style>
