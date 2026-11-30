<script lang="ts">
  import { router } from '../lib/router.svelte';
  import Account from './settings/Account.svelte';
  import Collections from './settings/Collections.svelte';
  import Feeds from './settings/Feeds.svelte';
  import Folders from './settings/Folders.svelte';
  import General from './settings/General.svelte';
  import Github from './settings/Github.svelte';
  import Opml from './settings/Opml.svelte';
  import Proxies from './settings/Proxies.svelte';

  const sections = [
    { slug: 'feeds', label: '订阅', page: Feeds },
    { slug: 'folders', label: '文件夹', page: Folders },
    { slug: 'github', label: 'GitHub', page: Github },
    { slug: 'collections', label: '公开集合', page: Collections },
    { slug: 'proxies', label: '代理', page: Proxies },
    { slug: 'opml', label: 'OPML', page: Opml },
    { slug: 'general', label: '通用', page: General },
    { slug: 'account', label: '账户', page: Account },
  ] as const;

  const slug = $derived(router.path.split('/')[2] ?? '');
  const section = $derived(sections.find((s) => s.slug === slug));
  const Page = $derived(section?.page);

  $effect(() => {
    if (!section) router.navigate('/settings/feeds', { replace: true });
  });
</script>

<div class="settings">
  <header class="top">
    <a href="/unread" class="back">← 返回阅读</a>
    <h1>设置</h1>
  </header>
  <nav class="tabs" aria-label="设置分区">
    {#each sections as s (s.slug)}
      <a href="/settings/{s.slug}" class:active={s.slug === slug} aria-current={s.slug === slug ? 'page' : undefined}
        >{s.label}</a
      >
    {/each}
  </nav>
  <main class="page">
    {#if Page}
      <Page />
    {/if}
  </main>
</div>

<style>
  .settings {
    max-width: 60rem;
    margin: 0 auto;
    padding: 1rem 1rem 4rem;
  }
  .top {
    display: flex;
    align-items: baseline;
    gap: 1rem;
  }
  .top h1 {
    margin: 0.5rem 0;
    font-size: 1.4rem;
  }
  .back {
    text-decoration: none;
  }
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem;
    border-bottom: 1px solid var(--border);
    margin-bottom: 1.25rem;
  }
  .tabs a {
    padding: 0.45rem 0.8rem;
    color: var(--muted);
    text-decoration: none;
    border-bottom: 2px solid transparent;
    margin-bottom: -1px;
  }
  .tabs a.active {
    color: var(--text);
    border-bottom-color: var(--accent);
  }
</style>
