<script lang="ts">
  // Number with its unit drawn inside the same box (native spin buttons hidden in CSS).
  import type { HTMLInputAttributes } from 'svelte/elements';

  let { id, value = $bindable(), unit, ...rest }: { id: string; value?: number | null; unit?: string } & HTMLInputAttributes =
    $props();
</script>

<span class="num"
  ><input
    class="num__input"
    {id}
    name={id}
    type="number"
    inputmode="numeric"
    bind:value
    aria-describedby={unit ? `${id}-unit` : undefined}
    {...rest}
  />{#if unit}<span class="num__unit" id="{id}-unit">{unit}</span>{/if}</span
>
