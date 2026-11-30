<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { errorMessage } from './lib/api/client';
  import { router } from './lib/router.svelte';
  import { data } from './lib/stores/data.svelte';
  import { session } from './lib/stores/session.svelte';
  import Login from './routes/Login.svelte';
  import Reader from './routes/Reader.svelte';
  import Settings from './routes/Settings.svelte';
  import Setup from './routes/Setup.svelte';

  let error = $state<string | null>(null);
  let ready = $state(false);

  onMount(async () => {
    try {
      await session.load();
    } catch (e) {
      error = errorMessage(e);
    }
  });

  // (Re)load the shared data whenever a session starts; drop it when it ends.
  $effect(() => {
    if (!session.authenticated) {
      ready = false;
      return;
    }
    untrack(() => {
      data
        .loadAll()
        .then(() => (ready = true))
        .catch((e: unknown) => (error = errorMessage(e)));
    });
  });

  const inSettings = $derived(router.path === '/settings' || router.path.startsWith('/settings/'));
</script>

{#if error}
  <main class="auth">
    <div class="card">
      <h1>NanoRSS</h1>
      <p class="banner error" role="alert">{error}</p>
      <button onclick={() => location.reload()}>重试</button>
    </div>
  </main>
{:else if !session.loaded}
  <p class="muted center">加载中…</p>
{:else if session.needsSetup}
  <Setup />
{:else if !session.authenticated}
  <Login />
{:else if !ready}
  <p class="muted center">加载中…</p>
{:else}
  {#if !session.https}
    <p class="banner warn https">未启用 HTTPS：会话 Cookie 不带 Secure 标志。公网部署请使用 HTTPS 反向代理。</p>
  {/if}
  {#if inSettings}
    <Settings />
  {:else}
    <Reader />
  {/if}
{/if}

<style>
  .center {
    text-align: center;
    padding-top: 30vh;
  }
  .https {
    position: fixed;
    bottom: 0.75rem;
    right: 0.75rem;
    max-width: 22rem;
    z-index: 40;
    font-size: 0.85rem;
  }
</style>
