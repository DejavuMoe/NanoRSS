<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';

  let {
    kind,
    title,
    body,
    role,
    id,
    children,
  }: { kind: 'danger' | 'warn' | 'ok'; title?: string | null; body?: string | null; role?: 'alert' | 'status'; id?: string; children?: Snippet } =
    $props();
</script>

<div class="notice notice--{kind}" {role} {id}>
  <Icon id={kind === 'ok' ? 'check-circle' : 'alert'} cls="notice__icon" />
  <div class="notice__text">
    {#if title}<span class="notice__title">{title}</span>{/if}
    {#if body}<span>{body}</span>{/if}
    {@render children?.()}
  </div>
</div>
