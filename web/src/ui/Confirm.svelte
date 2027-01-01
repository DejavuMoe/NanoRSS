<script lang="ts">
  // A control that confirms in place (see `arm` in lib/ui.svelte.ts). The trigger keeps its box while armed, and
  // Cancel + Confirm are laid over its neighbours from its end edge, so nothing in the row moves.
  import { tick, untrack, type Snippet } from 'svelte';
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
    children: Snippet;
    disabled?: boolean;
    /** Hook the page finds the trigger by, to give it the focus back. */
    'data-del'?: number;
  } = $props();

  let el: HTMLButtonElement;
  let root = $state<HTMLElement>();
  const on = $derived(arm.is(key));
  // armed → running (lib/model/arm.ts): from the confirming press until the action is over
  const busy = $derived(arm.running(key));
  const aria = (k: string): string => k.replace('Ctrl+', 'Control+').replace('⌘+', 'Meta+');

  // If the trigger becomes disabled while armed (and not running), disarm it immediately.
  $effect(() => {
    if (disabled && on && !busy && !running) untrack(() => arm.clear());
  });

  /** Cancel: back to the trigger, but not while the action runs (its busy state has to stay visible). */
  function back(): void {
    if (busy || running) return;
    arm.clear();
    void tick().then(() => el?.focus());
  }
  async function go(): Promise<void> {
    // already running from somewhere else (a shortcut), or the press that armed it could still be this one
    if (running || !arm.start(key)) return;
    try {
      await run();
    } finally {
      arm.finish(key);
    }
  }
</script>

<span class={['arm', { 'is-armed': on }]} bind:this={root}>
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
    <span
      class="arm__live"
      role="group"
      aria-label={confirm}
      {@attach (node) => armed(node, { root: () => root, refocus: back, running: () => busy || running })}
    >
      {#if note}<span class="arm__note">{note}</span>{/if}
      <button type="button" class={['btn arm__cancel', { 'btn--sm': !big }]} aria-disabled={busy || running || undefined} onclick={back}>{tr('取消')}</button>
      <button
        type="button"
        class={['btn arm__go', safe ? 'btn--primary' : 'btn--danger-solid', { 'btn--sm': !big }]}
        aria-busy={busy || running || undefined}
        onclick={go}>{confirm}</button
      >
    </span>
  {/if}
</span>
