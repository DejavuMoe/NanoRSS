<script lang="ts">
  // A feed's site icon when the server has one (fetched through the feed's own route and served from our origin),
  // else the monogram. An icon that fails to load falls back to the monogram too.
  import type { Feed } from '../lib/api/types';
  import { data } from '../lib/stores/data.svelte';
  import { monogram } from '../lib/model/text.ts';

  let { feed }: { feed: Feed | undefined } = $props();
  // which icon failed: of which feed, in which version (another feed may have an icon of the same version)
  let broken = $state<string | null>(null);
  const iconKey = $derived(feed?.icon ? `${feed.id}:${feed.icon}` : null);
  const show = $derived(!!iconKey && iconKey !== broken && (data.settings?.fetch_favicons ?? true));
</script>

{#if show && feed}
  <img
    class="favicon"
    src="/api/v1/feeds/{feed.id}/icon?v={feed.icon}"
    alt=""
    width="20"
    height="20"
    decoding="async"
    onerror={() => (broken = iconKey)}
  />
{:else}
  <span class="mono-mark" aria-hidden="true">{monogram(feed?.title)}</span>
{/if}
