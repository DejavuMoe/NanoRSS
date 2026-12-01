<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { errorText } from './lib/errors';
  import { tr } from './lib/i18n.svelte';
  import { phase, type SharedIs } from './lib/model/boot.ts';
  import { router } from './lib/router.svelte';
  import { data } from './lib/stores/data.svelte';
  import { session } from './lib/stores/session.svelte';
  import { shell } from './lib/stores/shell.svelte';
  import { arm } from './lib/ui.svelte';
  import Login from './routes/Login.svelte';
  import Reader from './routes/Reader.svelte';
  import Settings from './routes/Settings.svelte';
  import Setup from './routes/Setup.svelte';
  import AddDialog from './dialogs/AddDialog.svelte';
  import HelpDialog from './dialogs/HelpDialog.svelte';
  import Palette from './dialogs/Palette.svelte';
  import Icon from './ui/Icon.svelte';
  import Notice from './ui/Notice.svelte';
  import Toasts from './ui/Toasts.svelte';

  /** Why the app could not start: the session state or the shared data could not be read. */
  let error = $state<unknown>(null);
  let shared = $state<SharedIs>('loading');
  const at = $derived(phase(session.is, error != null, shared));

  onMount(() => {
    session.load().catch((e: unknown) => (error = e));
  });

  // (Re)load the shared data whenever a session starts. When one ends, nothing of it stays open for the next.
  $effect(() => {
    const signedIn = session.is === 'in';
    untrack(() => {
      if (!signedIn) {
        shell.close();
        arm.clear();
        return;
      }
      shared = 'loading';
      data.loadAll().then(
        () => (shared = 'ready'),
        (e: unknown) => {
          error = e;
          shared = 'failed';
        },
      );
    });
  });

  const inSettings = $derived(router.path === '/settings' || router.path.startsWith('/settings/'));

  $effect(() => {
    if (at === 'setup' || at === 'signed-out') document.title = `${at === 'setup' ? tr('初始化') : tr('登录')} · NanoRSS`;
  });
</script>

{#if at === 'failed'}
  <main class="auth">
    <div class="auth__card">
      <div class="auth__head">
        <span class="auth__mark"><Icon id="logo" /></span>
        <h1>NanoRSS</h1>
      </div>
      <Notice kind="danger" role="alert" body={errorText(error)} />
      <button type="button" class="btn btn--primary btn--block btn--lg" onclick={() => location.reload()}>{tr('重试')}</button>
    </div>
  </main>
{:else if at === 'setup'}
  <Setup />
{:else if at === 'signed-out'}
  <Login />
{:else if at === 'ready'}
  {#if inSettings}<Settings />{:else}<Reader />{/if}
  <!-- the palette first: switching from it to another dialog closes it before the next one opens -->
  <Palette />
  <AddDialog />
  <HelpDialog />
{:else}
  <p class="sr" role="status">{tr('加载中…')}</p>
{/if}

<Toasts />
