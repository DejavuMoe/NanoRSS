<script lang="ts">
  // First letter of a feed title, a quiet monogram (no remote favicons: CSP and privacy).
  import { monogram } from '../lib/model/text.ts';

  let { title }: { title: string | null | undefined } = $props();
</script>

<span class="mono-mark" aria-hidden="true">{monogram(title)}</span>
