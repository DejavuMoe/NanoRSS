<script lang="ts">
  let { id, cls = '' }: { id: string; cls?: string } = $props();
</script>

<svg class="icon {cls}" aria-hidden="true"><use href="#i-{id}" /></svg>
