<script lang="ts">
  import { errorMessage } from '../lib/api/client';
  import { relative } from '../lib/format';
  import { data } from '../lib/stores/data.svelte';
  import { entries } from '../lib/stores/entries.svelte';
  import type { View } from '../lib/api/types';

  let {
    title,
    entryHref,
    viewHref,
    onreload,
    onmenu,
    confirming = $bindable(false),
  }: {
    title: string;
    entryHref: (id: number) => string;
    /** Set for feed/folder scopes, which can switch between views. */
    viewHref?: (view: View) => string;
    onreload: () => void;
    onmenu: () => void;
    confirming?: boolean;
  } = $props();

  let notice = $state<string | null>(null);
  let sentinel = $state<HTMLElement | null>(null);

  async function markAll(): Promise<void> {
    if (!confirming) {
      confirming = true;
      return;
    }
    confirming = false;
    try {
      const n = await entries.markAllRead();
      notice = `已将 ${n} 篇标为已读`;
    } catch (e) {
      notice = errorMessage(e);
    }
  }

  // Load the next page when the end of the list scrolls into view.
  $effect(() => {
    const el = sentinel;
    if (!el) return;
    const io = new IntersectionObserver((seen) => {
      if (seen.some((s) => s.isIntersecting)) void entries.more();
    });
    io.observe(el);
    return () => io.disconnect();
  });

  $effect(() => {
    const id = entries.selectedId;
    if (id != null) document.getElementById(`entry-${id}`)?.scrollIntoView({ block: 'nearest' });
  });

  $effect(() => {
    if (!notice) return;
    const t = setTimeout(() => (notice = null), 4000);
    return () => clearTimeout(t);
  });
</script>

<section class="list" aria-label="文章列表">
  <header class="bar">
    <button class="icon menu" onclick={onmenu} aria-label="打开导航">☰</button>
    <h2>{title}</h2>
    {#if viewHref}
      <span class="views">
        <a href={viewHref('unread')} class:on={entries.scope.view === 'unread'}>未读</a>
        <a href={viewHref('all')} class:on={entries.scope.view === 'all'}>全部</a>
      </span>
    {/if}
    <button class="icon" onclick={onreload} title="刷新列表 (r)" aria-label="刷新列表">↻</button>
    {#if entries.scope.view !== 'starred'}
      <button class="small" class:danger={confirming} onclick={markAll} title="全部标为已读 (Shift+A)">
        {confirming ? '确认全部已读？' : '全部已读'}
      </button>
      {#if confirming}<button class="small" onclick={() => (confirming = false)}>取消</button>{/if}
    {/if}
  </header>

  {#if notice}<p class="notice" role="status">{notice}</p>{/if}
  {#if entries.error}<p class="banner error" role="alert">{entries.error}</p>{/if}

  <ol>
    {#each entries.items as e (e.id)}
      <li id="entry-{e.id}" class:selected={entries.selectedId === e.id} class:read={e.read}>
        <a href={entryHref(e.id)}>
          <span class="meta">
            {#if !e.read}<span class="dot" aria-label="未读"></span>{/if}
            <span class="feed">{data.feedById.get(e.feed_id)?.title ?? ''}</span>
            {#if e.starred}<span class="star" aria-label="已加星标">★</span>{/if}
            <time datetime={new Date(e.sort_at * 1000).toISOString()}>{relative(e.sort_at)}</time>
          </span>
          <span class="title">{e.title || '（无标题）'}</span>
          {#if e.summary_text}<span class="summary">{e.summary_text}</span>{/if}
        </a>
      </li>
    {/each}
  </ol>

  {#if entries.loading}
    <p class="muted pad">加载中…</p>
  {:else if entries.items.length === 0 && !entries.error}
    <p class="muted pad">{entries.scope.view === 'unread' ? '没有未读文章 🎉' : '没有文章'}</p>
  {/if}
  {#if entries.next}
    <div bind:this={sentinel}>
      <button class="more" onclick={() => entries.more()} disabled={entries.loading}>加载更多</button>
    </div>
  {/if}
</section>

<style>
  .list {
    display: flex;
    flex-direction: column;
    min-width: 0;
    height: 100%;
    overflow-y: auto;
  }
  .bar {
    position: sticky;
    top: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.6rem 0.75rem;
    background: var(--bg);
    border-bottom: 1px solid var(--border);
  }
  h2 {
    flex: 1;
    margin: 0;
    font-size: 1rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .views a {
    font-size: 0.85rem;
    color: var(--muted);
    text-decoration: none;
    padding: 0.1rem 0.4rem;
    border-radius: 4px;
  }
  .views a.on {
    color: var(--text);
    background: var(--hover);
  }
  .menu {
    display: none;
  }
  ol {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li a {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    padding: 0.6rem 0.75rem;
    border-bottom: 1px solid var(--border);
    color: var(--text);
    text-decoration: none;
  }
  li a:hover {
    background: var(--surface);
  }
  li.selected a {
    background: var(--hover);
    box-shadow: inset 3px 0 0 var(--accent);
  }
  li.read .title {
    color: var(--muted);
    font-weight: 400;
  }
  .meta {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.78rem;
    color: var(--muted);
  }
  .feed {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dot {
    width: 0.5rem;
    height: 0.5rem;
    border-radius: 50%;
    background: var(--accent);
    flex: none;
  }
  .star {
    color: var(--accent);
  }
  .title {
    font-weight: 600;
    line-height: 1.35;
  }
  .summary {
    font-size: 0.85rem;
    color: var(--muted);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .pad {
    padding: 1rem 0.75rem;
  }
  .more {
    margin: 0.75rem;
    width: calc(100% - 1.5rem);
  }
  .notice {
    margin: 0.5rem 0.75rem 0;
    font-size: 0.85rem;
    color: var(--muted);
  }
  @media (max-width: 1023px) {
    .menu {
      display: inline-flex;
    }
  }
</style>
