<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';

  let {
    kind,
    title,
    body,
    role,
    children,
  }: { kind: 'danger' | 'warn' | 'ok'; title?: string | null; body?: string | null; role?: 'alert' | 'status'; children?: Snippet } = $props();
</script>

<div class="notice notice--{kind}" {role}>
  <Icon id={kind === 'ok' ? 'check-circle' : 'alert'} cls="notice__icon" />
  <div class="notice__text">
    {#if title}<span class="notice__title">{title}</span>{/if}
    {#if body}<span>{body}</span>{/if}
    {@render children?.()}
  </div>
</div>
