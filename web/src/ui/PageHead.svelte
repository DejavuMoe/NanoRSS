<script lang="ts">
  import type { Snippet } from 'svelte';

  let { title, desc, actions }: { title: string; desc?: string; actions?: Snippet } = $props();
</script>

<header class="pagehead">
  <div class="pagehead__text">
    <h1 tabindex="-1">{title}</h1>
    {#if desc}<p>{desc}</p>{/if}
  </div>
  {#if actions}<div class="pagehead__actions">{@render actions()}</div>{/if}
</header>
