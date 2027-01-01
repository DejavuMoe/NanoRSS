<script lang="ts">
  // Sticky save bar shared by settings pages; always present, so nothing moves when it activates.
  import { tr } from '../lib/i18n.svelte';

  let {
    dirty,
    busy = false,
    disabled = false,
    ondiscard,
    onsave,
    text = $bindable(),
  }: { dirty: boolean; busy?: boolean; disabled?: boolean; ondiscard: () => void; onsave: () => void; text?: HTMLElement } = $props();
</script>

<div class={['savebar', { 'is-dirty': dirty }]}>
  <span class="savebar__text" tabindex="-1" role="status" bind:this={text}>{dirty ? tr('有未保存的修改') : tr('所有修改已保存')}</span>
  <!-- while a save is on its way there is nothing to discard yet: its answer decides what is saved -->
  <button type="button" class="btn" disabled={!dirty || busy || disabled} onclick={ondiscard}>{tr('放弃修改')}</button>
  <button
    type="button"
    class="btn btn--primary"
    aria-busy={busy || undefined}
    disabled={!dirty || disabled}
    onclick={() => !busy && !disabled && onsave()}>{tr('保存')}</button
  >
</div>
