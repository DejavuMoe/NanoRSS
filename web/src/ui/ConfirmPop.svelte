<script lang="ts">
  // The one confirm popover (role=alertdialog), anchored under its trigger and flipped above without room.
  // Focus starts on Cancel; Esc, Cancel or a click outside closes it and returns focus to the trigger.
  import { tick } from 'svelte';
  import { tr } from '../lib/i18n.svelte';
  import { confirmer, place, POPOVER, topLayer, type Confirm } from '../lib/ui.svelte';

  let pop = $state<HTMLDivElement>();
  let cancel = $state<HTMLButtonElement>();
  // keep the last content while the popover fades out
  let shown = $state<Confirm | null>(null);
  let busy = $state(false);

  $effect(() => {
    const c = confirmer.current;
    if (c) {
      shown = c;
      busy = false;
      void tick().then(() => {
        if (!pop || !confirmer.anchor) return;
        topLayer(pop, true);
        place(pop, confirmer.anchor);
        cancel?.focus();
      });
    } else topLayer(pop, false);
  });

  function reposition(): void {
    if (confirmer.current && pop && confirmer.anchor?.isConnected) place(pop, confirmer.anchor);
  }
  async function go(): Promise<void> {
    if (!shown || busy) return;
    busy = true;
    try {
      await shown.run();
    } finally {
      busy = false;
      confirmer.close();
    }
  }
</script>

<svelte:window onscrollcapture={reposition} onresize={reposition} />
<svelte:document
  onpointerdown={(ev) => {
    const t = ev.target as Element;
    if (confirmer.current && !pop?.contains(t) && !confirmer.anchor?.contains(t)) confirmer.close();
  }}
  onkeydowncapture={(ev) => {
    if (ev.key === 'Escape' && confirmer.current) {
      ev.preventDefault();
      ev.stopPropagation();
      confirmer.close(true);
    }
  }}
/>

{#if shown && (POPOVER || confirmer.current)}
  <div
    class="pop"
    id="pop"
    role="alertdialog"
    popover="manual"
    aria-labelledby="pop-title"
    aria-describedby={shown.body ? 'pop-body' : undefined}
    bind:this={pop}
  >
    <p class="pop__title" id="pop-title">{shown.title}</p>
    {#if shown.body}<p class="pop__body" id="pop-body">{shown.body}</p>{/if}
    <div class="pop__actions">
      <button type="button" class="btn btn--sm" bind:this={cancel} onclick={() => confirmer.close(true)}>{tr('取消')}</button>
      <button
        type="button"
        class="btn btn--sm {shown.safe ? 'btn--primary' : 'btn--danger-solid'}"
        class:is-busy={busy}
        aria-busy={busy || undefined}
        onclick={go}>{shown.confirm}</button
      >
    </div>
  </div>
{/if}
