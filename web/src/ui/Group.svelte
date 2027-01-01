<script lang="ts">
  // A titled group: heading outside, rows inside one bordered card.
  import type { Snippet } from 'svelte';

  let {
    title,
    desc,
    note,
    pad = false,
    badge,
    children,
  }: { title: string; desc?: string; note?: string; pad?: boolean; badge?: Snippet; children: Snippet } = $props();
</script>

<section class="group">
  <div class="group__head">
    <div class="group__title"><h2>{title}</h2>{@render badge?.()}</div>
    {#if desc}<p class="group__desc">{desc}</p>{/if}
  </div>
  <div class={['group__card', { 'group__card--pad': pad }]}>{@render children()}</div>
  {#if note}<p class="group__note">{note}</p>{/if}
</section>
