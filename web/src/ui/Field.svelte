<script lang="ts">
  // Stacked field: label and format hint on one header line, then the control and its error.
  // The control (rendered by the caller with this id) is pointed at the hint and the error.
  // While an error shows, the hint is hidden in place (it keeps its space): the error says the same thing, once.
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  import { describe } from './describe';

  let {
    id,
    label,
    hint,
    error,
    req = false,
    children,
  }: { id: string; label: string; hint?: string | Snippet; error?: string | null; req?: boolean; children: Snippet } =
    $props();

  $effect(() => describe(id, !!hint && !error, error));
</script>

<div class="field">
  <div class="field__head">
    <label class="field__label" id="{id}-label" for={id}>{label}{#if req}<span class="field__req" aria-hidden="true">*</span>{/if}</label>
    {#if hint}<span class={['field__hint', { 'is-off': !!error }]} id="{id}-hint">{#if typeof hint === 'string'}{hint}{:else}{@render hint()}{/if}</span>{/if}
  </div>
  {@render children()}
  {#if error}<p class="field__error" id="{id}-error"><Icon id="alert" /><span>{error}</span></p>{/if}
</div>
