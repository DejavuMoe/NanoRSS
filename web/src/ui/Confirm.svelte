<script lang="ts">
  // A control that confirms in place (see `arm` in lib/ui.svelte.ts). The trigger keeps its box while armed, and
  // Cancel + Confirm are laid over its neighbours from its end edge, so nothing in the row moves.
  import { tick, type Snippet } from 'svelte';
  import { tr } from '../lib/i18n.svelte';
  import { arm, armed } from '../lib/ui.svelte';

  let {
    key,
    cls = 'btn btn--danger',
    name,
    tipKey,
    confirm,
    note,
    safe = false,
    big = false,
    running = false,
    run,
    el = $bindable(),
    children,
    disabled,
    'data-del': del,
  }: {
    /** Identifies this confirmation; only one is armed at a time. */
    key: string;
    cls?: string;
    /** Accessible name and tooltip of an icon-only trigger. */
    name?: string;
    tipKey?: string;
    /** Label of the confirming button: says what will happen. */
    confirm: string;
    /** One line about the consequence. */
    note?: string;
    /** Destroys nothing: ink instead of red. */
    safe?: boolean;
    /** Full control height (next to inputs); rows use the small size. */
    big?: boolean;
    /** The action is running, started from somewhere else (a shortcut). */
    running?: boolean;
    run: () => unknown;
    el?: HTMLButtonElement;
    children: Snippet;
    disabled?: boolean;
    /** Hook the page finds the trigger by, to give it the focus back. */
    'data-del'?: number;
  } = $props();

  let root = $state<HTMLElement>();
  let busy = $state(false);
  const on = $derived(arm.is(key));
  const aria = (k: string): string => k.replace('Ctrl+', 'Control+').replace('⌘+', 'Meta+');

  function back(): void {
    arm.clear();
    void tick().then(() => el?.focus());
  }
  async function go(): Promise<void> {
    if (busy || !arm.ready()) return;
    busy = true;
    try {
      await run();
    } finally {
      busy = false;
      if (arm.is(key)) arm.clear();
    }
  }
</script>

<span class="arm" class:is-armed={on} bind:this={root}>
  <button
    bind:this={el}
    type="button"
    class="{cls} arm__trigger"
    aria-label={name}
    data-tip={name}
    data-tip-key={tipKey}
    aria-keyshortcuts={tipKey && aria(tipKey)}
    aria-expanded={on}
    inert={on}
    data-del={del}
    {disabled}
    onclick={() => arm.set(key)}>{@render children()}</button
  >
  {#if on}
    <span class="arm__live" role="group" aria-label={confirm} use:armed={{ root: () => root, refocus: back, running: () => busy || running }}>
      {#if note}<span class="arm__note">{note}</span>{/if}
      <button type="button" class="btn arm__cancel" class:btn--sm={!big} onclick={back}>{tr('取消')}</button>
      <button
        type="button"
        class="btn arm__go {safe ? 'btn--primary' : 'btn--danger-solid'}"
        class:btn--sm={!big}
        aria-busy={busy || running || undefined}
        onclick={go}>{confirm}</button
      >
    </span>
  {/if}
</span>
