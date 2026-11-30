<script lang="ts">
  import { router } from '../lib/router.svelte';
  import { data } from '../lib/stores/data.svelte';
  import type { Feed } from '../lib/api/types';

  let { onnavigate }: { onnavigate?: () => void } = $props();

  let collapsed = $state<Record<number, boolean>>({});

  const unfiled = $derived(data.feeds.filter((f) => f.folder_id == null || !data.folderById.has(f.folder_id)));

  function active(href: string): boolean {
    return router.path === href;
  }

  function badge(n: number | undefined): string {
    return n ? (n > 999 ? '999+' : String(n)) : '';
  }

  function broken(f: Feed): boolean {
    return !f.enabled || f.error_count > 0;
  }
</script>

{#snippet feedLink(f: Feed)}
  <a
    href="/feed/{f.id}"
    class="item feed"
    class:active={active(`/feed/${f.id}`)}
    class:dim={!f.enabled}
    title={f.last_error ?? f.url}
    onclick={() => onnavigate?.()}
  >
    <span class="name">{f.title}</span>
    {#if broken(f)}<span class="warn-dot" aria-label={f.enabled ? '抓取出错' : '已暂停'}>!</span>{/if}
    <span class="count">{badge(data.feedUnread[f.id])}</span>
  </a>
{/snippet}

<nav class="sidebar" aria-label="订阅">
  <div class="views">
    <a href="/unread" class="item" class:active={active('/unread')} onclick={() => onnavigate?.()}>
      <span class="name">未读</span><span class="count">{badge(data.unread)}</span>
    </a>
    <a href="/all" class="item" class:active={active('/all')} onclick={() => onnavigate?.()}>
      <span class="name">全部</span>
    </a>
    <a href="/starred" class="item" class:active={active('/starred')} onclick={() => onnavigate?.()}>
      <span class="name">星标</span><span class="count">{badge(data.starred)}</span>
    </a>
  </div>

  <div class="tree">
    {#each data.folders as folder (folder.id)}
      <div class="folder">
        <div class="folder-row">
          <button
            class="twisty"
            aria-expanded={!collapsed[folder.id]}
            aria-label={collapsed[folder.id] ? `展开 ${folder.name}` : `折叠 ${folder.name}`}
            onclick={() => (collapsed[folder.id] = !collapsed[folder.id])}>{collapsed[folder.id] ? '▸' : '▾'}</button
          >
          <a
            href="/folder/{folder.id}"
            class="item"
            class:active={active(`/folder/${folder.id}`)}
            onclick={() => onnavigate?.()}
          >
            <span class="name">{folder.name}</span><span class="count">{badge(data.folderUnread[folder.id])}</span>
          </a>
        </div>
        {#if !collapsed[folder.id]}
          <div class="children">
            {#each data.feedsIn(folder.id) as f (f.id)}{@render feedLink(f)}{/each}
          </div>
        {/if}
      </div>
    {/each}
    {#each unfiled as f (f.id)}{@render feedLink(f)}{/each}
    {#if data.feeds.length === 0}
      <p class="muted empty">还没有订阅。</p>
    {/if}
  </div>

  <div class="footer">
    <a href="/settings/feeds?add=1" class="item" onclick={() => onnavigate?.()}>＋ 添加订阅</a>
    <a href="/settings" class="item" onclick={() => onnavigate?.()}>设置</a>
  </div>
</nav>

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    height: 100%;
    padding: 0.75rem 0.5rem;
    gap: 0.75rem;
    overflow-y: auto;
  }
  .views,
  .footer {
    display: flex;
    flex-direction: column;
  }
  .footer {
    margin-top: auto;
    border-top: 1px solid var(--border);
    padding-top: 0.5rem;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.3rem 0.5rem;
    border-radius: 6px;
    color: var(--text);
    text-decoration: none;
    min-width: 0;
    flex: 1;
  }
  .item:hover {
    background: var(--hover);
  }
  .item.active {
    background: var(--hover);
    font-weight: 600;
  }
  .item.dim .name {
    color: var(--muted);
  }
  .name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    color: var(--muted);
    font-size: 0.8rem;
    font-variant-numeric: tabular-nums;
  }
  .warn-dot {
    color: var(--accent);
    font-weight: 700;
    font-size: 0.8rem;
  }
  .folder-row {
    display: flex;
    align-items: center;
  }
  .twisty {
    border: 0;
    background: none;
    color: var(--muted);
    width: 1.4rem;
    padding: 0;
    cursor: pointer;
  }
  .children {
    padding-left: 1.2rem;
    display: flex;
    flex-direction: column;
  }
  .tree {
    display: flex;
    flex-direction: column;
  }
  .empty {
    padding: 0 0.5rem;
  }
</style>
