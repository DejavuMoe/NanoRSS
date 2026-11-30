<script lang="ts">
  // Single-choice segmented control (radios), for fixed two-to-four option choices.
  let {
    name,
    items,
    value = $bindable(),
    label,
    onchange,
  }: { name: string; items: [string, string][]; value: string; label?: string; onchange?: (v: string) => void } = $props();
</script>

<div class="tabs" role={label ? 'radiogroup' : undefined} aria-label={label}>
  {#each items as [v, text] (v)}
    <label class="tabs__item"
      ><input type="radio" class="tabs__radio" {name} value={v} bind:group={value} onchange={() => onchange?.(v)} />{text}</label
    >
  {/each}
</div>
