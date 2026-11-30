<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { errorText } from './lib/errors';
  import { tr } from './lib/i18n.svelte';
  import { router } from './lib/router.svelte';
  import { data } from './lib/stores/data.svelte';
  import { session } from './lib/stores/session.svelte';
  import Login from './routes/Login.svelte';
  import Reader from './routes/Reader.svelte';
  import Settings from './routes/Settings.svelte';
  import Setup from './routes/Setup.svelte';
  import AddDialog from './dialogs/AddDialog.svelte';
  import HelpDialog from './dialogs/HelpDialog.svelte';
  import Palette from './dialogs/Palette.svelte';
  import ConfirmPop from './ui/ConfirmPop.svelte';
  import Icon from './ui/Icon.svelte';
  import Notice from './ui/Notice.svelte';
  import Toasts from './ui/Toasts.svelte';

  let error = $state<string | null>(null);
  let ready = $state(false);

  onMount(async () => {
    try {
      await session.load();
    } catch (e) {
      error = errorText(e);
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
        .catch((e: unknown) => (error = errorText(e)));
    });
  });

  const inSettings = $derived(router.path === '/settings' || router.path.startsWith('/settings/'));

  $effect(() => {
    if (session.loaded && !session.authenticated) document.title = `${session.needsSetup ? tr('初始化') : tr('登录')} · NanoRSS`;
  });
</script>

{#if error}
  <main class="auth">
    <div class="auth__card">
      <div class="auth__head">
        <span class="auth__mark"><Icon id="logo" /></span>
        <h1>NanoRSS</h1>
      </div>
      <Notice kind="danger" role="alert" body={error} />
      <button type="button" class="btn btn--primary btn--block btn--lg" onclick={() => location.reload()}>{tr('重试')}</button>
    </div>
  </main>
{:else if !session.loaded}
  <p class="sr" role="status">{tr('加载中…')}</p>
{:else if session.needsSetup}
  <Setup />
{:else if !session.authenticated}
  <Login />
{:else if !ready}
  <p class="sr" role="status">{tr('加载中…')}</p>
{:else}
  {#if inSettings}<Settings />{:else}<Reader />{/if}
  <!-- the palette first: switching from it to another dialog closes it before the next one opens -->
  <Palette />
  <AddDialog />
  <HelpDialog />
{/if}

<ConfirmPop />
<Toasts />
