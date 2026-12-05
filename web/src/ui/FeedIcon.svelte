<script lang="ts">
  // A feed's site icon when the server has one (fetched through the feed's own route and served from our origin),
  // else the monogram. An icon that fails to load falls back to the monogram too.
  import type { Feed } from '../lib/api/types';
  import { data } from '../lib/stores/data.svelte';
  import { monogram } from '../lib/model/text.ts';

  let { feed }: { feed: Feed | undefined } = $props();
  let broken = $state<number | null>(null);
  const show = $derived(!!feed?.icon && feed.icon !== broken && (data.settings?.fetch_favicons ?? true));
</script>

{#if show && feed}
  <img
    class="favicon"
    src="/api/v1/feeds/{feed.id}/icon?v={feed.icon}"
    alt=""
    width="20"
    height="20"
    decoding="async"
    onerror={() => (broken = feed.icon)}
  />
{:else}
  <span class="mono-mark" aria-hidden="true">{monogram(feed?.title)}</span>
{/if}
