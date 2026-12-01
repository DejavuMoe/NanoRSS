<script lang="ts">
  // Settings row: label and hint on the left, the control on the right.
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  import { describe } from './describe';

  let {
    id,
    label,
    hint,
    error,
    cls = '',
    children,
  }: { id?: string; label: string; hint?: string | Snippet; error?: string | null; cls?: string; children: Snippet } = $props();

  $effect(() => {
    if (id) describe(id, !!hint, error);
  });
</script>

<div class="srow {cls}">
  <div class="srow__text">
    {#if id}<label class="srow__label" id="{id}-label" for={id}>{label}</label>{:else}<span class="srow__label">{label}</span>{/if}
    {#if hint}<span class="srow__hint" id={id && `${id}-hint`}>{#if typeof hint === 'string'}{hint}{:else}{@render hint()}{/if}</span>{/if}
    {#if id && error}<p class="field__error" id="{id}-error"><Icon id="alert" /><span>{error}</span></p>{/if}
  </div>
  <div class="srow__control">{@render children()}</div>
</div>
