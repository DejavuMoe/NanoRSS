<script lang="ts">
  // Icon-only button: the label is its accessible name and its tooltip; `key` adds the shortcut.
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';

  let {
    icon,
    label,
    key,
    busy = false,
    cls = '',
    el = $bindable(),
    ...rest
  }: { icon: string; label: string; key?: string; busy?: boolean; cls?: string; el?: HTMLButtonElement } & HTMLButtonAttributes =
    $props();
  const aria = (k: string): string => k.replace('Ctrl+', 'Control+').replace('⌘+', 'Meta+').replace('Esc', 'Escape');
</script>

<button
  bind:this={el}
  type="button"
  class="iconbtn {cls}"
  class:is-busy={busy}
  aria-label={label}
  data-tip={label}
  data-tip-key={key}
  aria-keyshortcuts={key && aria(key)}
  aria-busy={busy || undefined}
  aria-disabled={busy || undefined}
  {...rest}><Icon id={icon} /></button>
