<script lang="ts">
  import type { Feed } from '../lib/api/types';
  import { feedStatus, STATUS_CLASS } from '../reader/status';

  let { feed }: { feed: Feed } = $props();
  const s = $derived(feedStatus(feed));
</script>

<span class={STATUS_CLASS[s.kind]}><span class="status__dot" aria-hidden="true"></span><span class="status__text">{s.text}</span></span>
