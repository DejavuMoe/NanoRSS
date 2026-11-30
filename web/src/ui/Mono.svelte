<script lang="ts">
  // First letter of a feed title, a quiet monogram (no remote favicons: CSP and privacy).
  let { title }: { title: string | null | undefined } = $props();
  const m = $derived(/[\p{L}\p{N}]/u.exec(title ?? ''));
</script>

<span class="mono-mark" aria-hidden="true">{m ? m[0].toUpperCase() : '#'}</span>
