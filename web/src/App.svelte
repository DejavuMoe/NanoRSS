<script lang="ts">
  import { onMount } from 'svelte';
  import { router, match } from './lib/router.svelte';
  import { api } from './lib/api/client';

  type SystemStatus = { version: string; started_at: number; db_size_bytes: number; https: boolean };

  let status = $state<SystemStatus | null>(null);
  let error = $state<string | null>(null);

  const views = [
    { href: '/unread', label: '未读' },
    { href: '/all', label: '全部' },
    { href: '/starred', label: '星标' },
  ];

  const feedParams = $derived(match('/feed/:id', router.path));

  onMount(() => {
    if (router.path === '/') router.navigate('/unread', { replace: true });
    api<SystemStatus>('GET', '/system/status')
      .then((s) => (status = s))
      .catch((e: unknown) => (error = e instanceof Error ? e.message : String(e)));
  });
</script>

<div class="shell">
  <aside class="sidebar">
    <h1 class="brand">NanoRSS</h1>
    <nav>
      {#each views as v (v.href)}
        <a href={v.href} class:active={router.path === v.href}>{v.label}</a>
      {/each}
    </nav>
  </aside>

  <main class="content">
    {#if status && !status.https}
      <p class="banner warn">未启用 HTTPS：登录会话将使用非 Secure cookie，请在公网部署时配置 HTTPS 反向代理。</p>
    {/if}

    <section class="placeholder">
      <h2>{feedParams ? `Feed #${feedParams.id}` : router.path}</h2>
      <p>阅读器界面将在 M5 实现。</p>
      {#if status}
        <p class="muted">后端 v{status.version} · 数据库 {(status.db_size_bytes / 1024).toFixed(0)} KiB</p>
      {:else if error}
        <p class="banner error">后端不可达：{error}</p>
      {/if}
    </section>
  </main>
</div>

<style>
  .shell {
    display: grid;
    grid-template-columns: 14rem 1fr;
    min-height: 100dvh;
  }
  .sidebar {
    border-right: 1px solid var(--border);
    padding: 1rem;
    background: var(--surface);
  }
  .brand {
    font-size: 1.1rem;
    margin: 0 0 1rem;
    color: var(--accent);
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  nav a {
    padding: 0.4rem 0.6rem;
    border-radius: 6px;
    color: var(--text);
    text-decoration: none;
  }
  nav a.active,
  nav a:hover {
    background: var(--hover);
  }
  .content {
    padding: 1.5rem;
    min-width: 0;
  }
  .banner {
    padding: 0.6rem 0.8rem;
    border-radius: 6px;
    margin: 0 0 1rem;
  }
  .warn {
    background: var(--warn-bg);
  }
  .error {
    background: var(--error-bg);
  }
  .muted {
    color: var(--muted);
  }
  @media (max-width: 767px) {
    .shell {
      grid-template-columns: 1fr;
    }
    .sidebar {
      border-right: none;
      border-bottom: 1px solid var(--border);
    }
    nav {
      flex-direction: row;
    }
  }
</style>
