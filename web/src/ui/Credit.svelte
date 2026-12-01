<script lang="ts">
  // Product credit closing the sidebar, the settings nav and the sign-in pages (the public page has its own copy).
  // Fixed wording, not translated.
  import Icon from './Icon.svelte';

  let { cls = '' }: { cls?: string } = $props();
</script>

<p class="credit {cls}">
  Powered by<a class="credit__brand" href="https://github.com/DejavuMoe/NanoRSS" target="_blank" rel="noopener noreferrer"
    ><Icon id="logo" cls="credit__mark" />NanoRSS</a
  >
</p>
