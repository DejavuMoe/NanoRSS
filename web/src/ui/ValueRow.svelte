<script lang="ts">
  import type { Snippet } from 'svelte';

  let { label, value, children }: { label: string; value?: string; children?: Snippet } = $props();
</script>

<div class="srow srow--value">
  <span class="srow__label">{label}</span><span class="srow__value">{#if children}{@render children()}{:else}{value}{/if}</span>
</div>
