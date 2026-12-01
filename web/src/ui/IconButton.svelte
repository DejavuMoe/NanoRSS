<script lang="ts">
  // Icon-only button: the label is its accessible name and its tooltip; `key` adds the shortcut. Busy is said
  // with aria-busy, which is also what the stylesheet draws the spinning icon from.
  // The attributes a caller may set are listed, not spread: Svelte's general spread is 3 KB of runtime.
  import type { MouseEventHandler } from 'svelte/elements';
  import Icon from './Icon.svelte';

  let {
    icon,
    label,
    key,
    busy = false,
    cls = '',
    el = $bindable(),
    onclick,
    disabled,
    'aria-pressed': pressed,
    'aria-expanded': expanded,
    'aria-controls': controls,
    'data-edit': edit,
    'data-rename': rename,
  }: {
    icon: string;
    label: string;
    key?: string;
    busy?: boolean;
    cls?: string;
    el?: HTMLButtonElement;
    onclick?: MouseEventHandler<HTMLButtonElement>;
    disabled?: boolean;
    'aria-pressed'?: boolean;
    'aria-expanded'?: boolean;
    'aria-controls'?: string;
    /** Hooks the page finds the button by, to give it the focus back. */
    'data-edit'?: number;
    'data-rename'?: number;
  } = $props();
  const aria = (k: string): string => k.replace('Ctrl+', 'Control+').replace('⌘+', 'Meta+').replace('Esc', 'Escape');
</script>

<button
  bind:this={el}
  type="button"
  class="iconbtn {cls}"
  aria-label={label}
  data-tip={label}
  data-tip-key={key}
  aria-keyshortcuts={key && aria(key)}
  aria-busy={busy || undefined}
  aria-disabled={busy || undefined}
  aria-pressed={pressed}
  aria-expanded={expanded}
  aria-controls={controls}
  data-edit={edit}
  data-rename={rename}
  {disabled}
  {onclick}><Icon id={icon} /></button>
