<script lang="ts">
  // Keys as drawn in help, the palette and the empty article pane: alternatives with "/", keys held together with
  // "+", keys pressed one after another with 「然后」, so Shift+A and g, then u never look alike.
  import { tr } from '../lib/i18n.svelte';
  import { keySteps } from '../lib/model/text.ts';

  let { keys }: { keys: string[] } = $props();
</script>

<span class="keys"
  >{#each keys as k, i (k)}{#if i}<span class="keys__sep">/</span>{/if}{#each keySteps(k) as step, j (j)}{#if j}<span class="keys__sep"
        >{tr('然后')}</span
      >{/if}{#each step as part, m (m)}{#if m}<span class="keys__sep">+</span>{/if}<kbd>{part}</kbd>{/each}{/each}{/each}</span
>
