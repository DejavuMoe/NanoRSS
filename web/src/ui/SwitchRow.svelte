<script lang="ts">
  import type { Snippet } from 'svelte';

  let {
    label,
    hint,
    checked = $bindable(false),
    disabled = false,
    onchange,
  }: { label: string; hint?: string | Snippet; checked?: boolean; disabled?: boolean; onchange?: () => void } = $props();
</script>

<label class="srow srow--switch">
  <span class="srow__text">
    <span class="srow__label">{label}</span>
    {#if hint}<span class="srow__hint">{#if typeof hint === 'string'}{hint}{:else}{@render hint()}{/if}</span>{/if}
  </span>
  <span class="srow__control"><input type="checkbox" role="switch" class="switch" bind:checked {disabled} {onchange} /></span>
</label>
