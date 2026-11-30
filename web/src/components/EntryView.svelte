<script lang="ts">
  import { errorMessage } from '../lib/api/client';
  import { dateTime, hostname } from '../lib/format';
  import { entries } from '../lib/stores/entries.svelte';

  let { onclose }: { onclose: () => void } = $props();

  let error = $state<string | null>(null);
  let body = $state<HTMLElement | null>(null);

  const e = $derived(entries.detail);

  async function run(fn: () => Promise<void>): Promise<void> {
    error = null;
    try {
      await fn();
    } catch (err) {
      error = errorMessage(err);
    }
  }

  // Links inside feed content always open in a new, isolated tab.
  function onBodyClick(ev: MouseEvent): void {
    const a = (ev.target as Element | null)?.closest('a');
    if (!a || !a.href) return;
    ev.preventDefault();
    window.open(a.href, '_blank', 'noopener,noreferrer');
  }

  // Lazy-load images and keep the reader scrolled to the top per entry.
  $effect(() => {
    if (!body || !e) return;
    for (const img of body.querySelectorAll('img')) img.loading = 'lazy';
    body.parentElement?.scrollTo(0, 0);
  });
</script>

<article class="view" aria-label="文章">
  {#if entries.detailError}
    <p class="banner error" role="alert">{entries.detailError}</p>
  {:else if e}
    <header class="bar">
      <button class="icon" onclick={onclose} aria-label="关闭文章" title="关闭 (Esc)">←</button>
      <span class="spacer"></span>
      <button class="small" onclick={() => run(() => entries.setRead(e.id, !e.read))} title="切换已读 (m)">
        {e.read ? '标为未读' : '标为已读'}
      </button>
      <button
        class="small"
        class:on={e.starred}
        onclick={() => run(() => entries.setStarred(e.id, !e.starred))}
        title="切换星标 (s)">{e.starred ? '★ 已加星标' : '☆ 星标'}</button
      >
      {#if e.url}
        <a class="small button" href={e.url} target="_blank" rel="noopener noreferrer" title="打开原文 (v)">原文 ↗</a>
      {/if}
    </header>
    {#if error}<p class="banner error" role="alert">{error}</p>{/if}
    <div class="inner">
      <h1>
        {#if e.url}<a href={e.url} target="_blank" rel="noopener noreferrer">{e.title || '（无标题）'}</a>
        {:else}{e.title || '（无标题）'}{/if}
      </h1>
      <p class="byline">
        <span>{e.feed_title}</span>
        {#if e.author}<span>· {e.author}</span>{/if}
        <span>· {dateTime(e.published_at ?? e.sort_at)}</span>
        {#if e.url}<span class="muted">· {hostname(e.url)}</span>{/if}
      </p>
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="content" bind:this={body} onclick={onBodyClick}>
        {#if e.content_html}
          <!-- Sanitised server-side (ammonia); the only HTML we render. -->
          {@html e.content_html}
        {:else if e.summary_text}
          <p>{e.summary_text}</p>
        {:else}
          <p class="muted">（没有正文）</p>
        {/if}
      </div>
      {#if e.enclosures?.length}
        <ul class="enclosures">
          {#each e.enclosures as enc (enc.url)}
            <li>
              <a href={enc.url} target="_blank" rel="noopener noreferrer">{enc.type ?? '附件'} · {hostname(enc.url)}</a>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  {:else}
    <p class="muted empty">选择一篇文章开始阅读</p>
  {/if}
</article>

<style>
  .view {
    min-width: 0;
    height: 100%;
    overflow-y: auto;
  }
  .bar {
    position: sticky;
    top: 0;
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.6rem 0.75rem;
    background: var(--bg);
    border-bottom: 1px solid var(--border);
  }
  .spacer {
    flex: 1;
  }
  .on {
    color: var(--accent);
  }
  .inner {
    max-width: 44rem;
    margin: 0 auto;
    padding: 1.25rem 1.25rem 4rem;
  }
  h1 {
    font-size: 1.5rem;
    line-height: 1.3;
    margin: 0 0 0.4rem;
  }
  h1 a {
    color: var(--text);
    text-decoration: none;
  }
  h1 a:hover {
    text-decoration: underline;
  }
  .byline {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    color: var(--muted);
    font-size: 0.85rem;
    margin: 0 0 1.5rem;
  }
  .content {
    font-size: 1.02rem;
    line-height: 1.75;
    overflow-wrap: anywhere;
  }
  .content :global(pre) {
    overflow-x: auto;
    padding: 0.75rem;
    background: var(--surface);
    border-radius: 6px;
  }
  .content :global(blockquote) {
    margin: 1rem 0;
    padding-left: 1rem;
    border-left: 3px solid var(--border);
    color: var(--muted);
  }
  .content :global(table) {
    border-collapse: collapse;
    display: block;
    overflow-x: auto;
  }
  .content :global(td),
  .content :global(th) {
    border: 1px solid var(--border);
    padding: 0.3rem 0.5rem;
  }
  .content :global(video),
  .content :global(audio) {
    max-width: 100%;
  }
  .enclosures {
    margin-top: 2rem;
    padding-left: 1.2rem;
    font-size: 0.9rem;
  }
  .empty {
    padding: 2rem;
    text-align: center;
  }
</style>
