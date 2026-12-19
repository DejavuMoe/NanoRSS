<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { sessionEpoch } from './lib/api/client';
  import { errorDetail, errorText } from './lib/errors';
  import { tr } from './lib/i18n.svelte';
  import { phase, type SharedIs } from './lib/model/boot.ts';
  import { router } from './lib/router.svelte';
  import { data } from './lib/stores/data.svelte';
  import { drafts } from './lib/stores/drafts.svelte';
  import { session } from './lib/stores/session.svelte';
  import { shell } from './lib/stores/shell.svelte';
  import { arm, clearFlashes, toast, toasts } from './lib/ui.svelte';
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

  /** Why the app could not start: the session state could not be read. Nothing else stops the whole app. */
  let error = $state<unknown>(null);
  let shared = $state<SharedIs>('loading');
  const at = $derived(phase(session.is, error != null, shared));
  // A wait that lasts is shown as the page's outline (never a blank screen); a short one shows nothing at all.
  let slow = $state(false);

  onMount(() => {
    session.load().catch((e: unknown) => (error = e));
  });
  // Every wait counts from its own start: signing in again later waits 300 ms before its outline shows too.
  $effect(() => {
    slow = false;
    if (at !== 'starting' && at !== 'loading') return;
    const t = setTimeout(() => (slow = true), 300);
    return () => clearTimeout(t);
  });

  const READER = ['feeds', 'folders', 'counters', 'settings'] as const;
  let reportedReaderEpoch = -1;
  /** A part the reader needs could not be read: said once per session when entering Reader, with Retry. */
  function readerFailed(epoch: number): void {
    const failed = data.failure(READER);
    if (failed == null || epoch !== sessionEpoch || inSettings) return;
    reportedReaderEpoch = epoch;
    toast(tr('无法读取订阅列表：{error}', { error: errorText(failed) }), {
      label: tr('重试'),
      run: () => void data.loadAll(READER).then(() => readerFailed(epoch)),
    });
  }

  // (Re)load the shared data whenever a session starts. When one ends, nothing of it stays open for the next.
  $effect(() => {
    const signedIn = session.is === 'in';
    untrack(() => {
      if (!signedIn) {
        reportedReaderEpoch = -1;
        shell.close();
        arm.reset();
        drafts.clear();
        toasts.length = 0;
        clearFlashes();
        return;
      }
      shared = 'loading';
      const epoch = sessionEpoch;
      void data.loadAll().then(() => {
        if (epoch !== sessionEpoch) return;
        shared = 'ready';
      });
    });
  });

  // A part that could not be read is said by each settings section that needs it, in its place. The reader
  // surfaces a partial boot failure reactively when entering Reader (not only once at boot if landing on /settings/*).
  $effect(() => {
    const ready = at === 'ready';
    const inReader = !inSettings;
    const failed = data.failure(READER);
    const epoch = sessionEpoch;
    untrack(() => {
      if (!ready || failed == null) {
        reportedReaderEpoch = -1;
        return;
      }
      if (inReader && reportedReaderEpoch !== epoch) readerFailed(epoch);
    });
  });

  // Closing or reloading the page would lose settings that are not saved: the browser asks first. It listens
  // only meanwhile (a page that always listens is kept out of the browser's back/forward cache).
  $effect(() => {
    if (!drafts.any()) return;
    const ask = (ev: BeforeUnloadEvent): void => ev.preventDefault();
    window.addEventListener('beforeunload', ask);
    return () => window.removeEventListener('beforeunload', ask);
  });

  const inSettings = $derived(router.path === '/settings' || router.path.startsWith('/settings/'));

  $effect(() => {
    if (at === 'setup' || at === 'signed-out') document.title = `${at === 'setup' ? tr('初始化') : tr('登录')} · NanoRSS`;
  });
</script>

{#if at === 'failed'}
  <!-- the sign-in card's place and build: its top edge stays put, what it says grows downward -->
  <main class="auth">
    <div class="auth__card">
      <div class="auth__head">
        <span class="auth__mark"><Icon id="logo" /></span>
        <h1>{tr('无法连接到 NanoRSS')}</h1>
      </div>
      <Notice kind="danger" role="alert" body={errorText(error)}
        >{#if errorDetail(error)}<span class="notice__detail">{errorDetail(error)}</span>{/if}</Notice
      >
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
  {#if slow && at === 'loading' && inSettings}
    <!-- the outline of the settings page that is coming (the reader's panes draw their own as they load) -->
      <div class="settings boot" aria-hidden="true">
        <div class="settings__nav"></div>
        <div class="settings__main">
          <div class="settings__inner">
            <span class="skeleton skeleton--title boot__title"></span>
            <div class="group__card">
              {#each [0, 1, 2, 3] as i (i)}<div class="srow"><span class="skeleton skeleton--label"></span><span class="skeleton skeleton--control"></span></div>{/each}
            </div>
          </div>
        </div>
      </div>
  {/if}
{/if}

<Toasts />
