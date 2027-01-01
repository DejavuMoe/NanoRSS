<script lang="ts">
  // Number with its unit drawn inside the same box (native spin buttons hidden in CSS).
  let {
    id,
    value = $bindable(),
    unit,
    min,
    max,
    required = false,
    disabled = false,
  }: { id: string; value?: number | null; unit?: string; min: number | string; max: number | string; required?: boolean; disabled?: boolean } =
    $props();
</script>

<span class={['num', { 'is-disabled': disabled }]}
  ><input
    class="num__input"
    {id}
    name={id}
    type="number"
    inputmode="numeric"
    bind:value
    aria-describedby={unit ? `${id}-unit` : undefined}
    {min}
    {max}
    {required}
    {disabled}
  />{#if unit}<span class="num__unit" id="{id}-unit">{unit}</span>{/if}</span
>
