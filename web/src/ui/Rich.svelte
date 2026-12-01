<script lang="ts">
  // A translated sentence with one part that is markup: `text` keeps a {placeholder} where the children go
  // (tr() leaves a placeholder it was given no value for). <Rich text={tr('按 {key} 查看')}><kbd>?</kbd></Rich>
  import type { Snippet } from 'svelte';

  let { text, children }: { text: string; children: Snippet } = $props();
  const parts = $derived(text.split(/\{\w+\}/));
</script>

{parts[0]}{@render children()}{parts[1]}
