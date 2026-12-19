<script lang="ts">
  // Select-only combobox (WAI-ARIA APG): focus stays on the button, the option list is a top-layer popover.
  import { tick } from 'svelte';
  import { place, POPOVER, tipHide, topLayer } from '../lib/ui.svelte';
  import Icon from './Icon.svelte';

  import type { Opt } from '../lib/options';
  let {
    id,
    options,
    value = $bindable(''),
    controlled = false,
    onchange,
    menuLabel,
    cls = '',
    disabled = false,
  }: {
    id: string;
    options: Opt[];
    value?: string;
    /** Parent owns `value`: picking an option calls `onchange` without mutating `value` locally. */
    controlled?: boolean;
    onchange?: (v: string) => void;
    /** The list is a set of actions: the button keeps this label, holds no value, and every pick fires onchange. */
    menuLabel?: string;
    cls?: string;
    /** Off while something it would start is running: it neither opens nor reacts to keys (it stays focusable). */
    disabled?: boolean;
  } = $props();

  let open = $state(false);
  let active = $state(-1);
  let btn: HTMLButtonElement;
  let menu = $state<HTMLDivElement>();
  let openedAt = 0;
  const foundIdx = $derived(menuLabel != null ? 0 : options.findIndex((o) => o[0] === value));
  const idx = $derived(foundIdx >= 0 ? foundIdx : 0);
  // Do not pretend options[0] is selected when `value` is missing from `options`.
  const cur = $derived(menuLabel != null ? (['', ''] as Opt) : foundIdx >= 0 ? options[foundIdx]! : (['', ''] as Opt));

  $effect(() => {
    if ((disabled || !options.length) && open) hide(false);
  });

  async function show(at: number): Promise<void> {
    if (disabled || !options.length) return;
    tipHide();
    active = Math.max(0, Math.min(at, options.length - 1));
    open = true;
    openedAt = Date.now();
    await tick();
    // closed again while the list was being drawn (a second press, Esc, a press outside): nothing to show
    if (!open || !menu) return;
    topLayer(menu, true);
    place(menu, btn);
    reveal();
  }
  function hide(refocus = true): void {
    if (!open) return;
    open = false;
    active = -1;
    topLayer(menu, false);
    if (refocus) btn.focus();
  }
  function set(i: number): void {
    const o = options[i];
    if (!o) return;
    if (menuLabel != null) onchange?.(o[0]);
    else if (o[0] !== value) {
      if (!controlled) value = o[0];
      onchange?.(o[0]);
    }
  }
  function move(i: number): void {
    if (!options.length) return;
    active = (i + options.length) % options.length;
    void tick().then(reveal);
  }
  function reveal(): void {
    const opt = menu?.querySelector<HTMLElement>('.is-active');
    if (!menu || !opt) return;
    if (opt.offsetTop < menu.scrollTop) menu.scrollTop = opt.offsetTop - 4;
    else if (opt.offsetTop + opt.offsetHeight > menu.scrollTop + menu.clientHeight)
      menu.scrollTop = opt.offsetTop + opt.offsetHeight - menu.clientHeight + 4;
  }
  function typeahead(k: string, from: number): number {
    for (let i = 0; i < options.length; i++) {
      const n = (from + i) % options.length;
      if (options[n]![1].toLowerCase().startsWith(k.toLowerCase())) return n;
    }
    return -1;
  }
  function onkeydown(ev: KeyboardEvent): void {
    const k = ev.key;
    if (ev.isComposing || disabled || !options.length) return;
    const printable = k.length === 1 && /\S/.test(k) && !ev.ctrlKey && !ev.metaKey && !ev.altKey;
    if (open) {
      if (k === 'ArrowDown' || k === 'ArrowUp') move(active + (k === 'ArrowDown' ? 1 : -1));
      else if (k === 'Home' || k === 'PageUp') move(0);
      else if (k === 'End' || k === 'PageDown') move(options.length - 1);
      else if (k === 'Enter' || k === ' ') {
        set(active);
        hide();
      } else if (k === 'Escape') {
        ev.stopPropagation();
        hide();
      } else if (k === 'Tab') {
        // Tab picks the highlighted value of a select (as a native one does), but never runs an action of a
        // menu: tabbing past the bulk bar's menus must not move or reroute anything
        if (menuLabel == null) set(active);
        hide(false);
        return;
      } else if (printable) {
        const n = typeahead(k, active + 1);
        if (n >= 0) move(n);
      } else return;
      ev.preventDefault();
      return;
    }
    if (k === 'ArrowDown' || k === 'ArrowUp' || k === 'Enter' || k === ' ') void show(idx);
    else if (k === 'Home' || k === 'End') void show(k === 'Home' ? 0 : options.length - 1);
    else if (printable) {
      const n = typeahead(k, 0);
      void show(n >= 0 ? n : idx);
    } else return;
    ev.preventDefault();
  }
  function outside(ev: Event): void {
    const t = ev.target as Node;
    if (open && !btn.contains(t) && !menu?.contains(t)) hide(false);
  }
  function onscroll(ev: Event): void {
    if (open && Date.now() - openedAt > 200 && !menu?.contains(ev.target as Node)) hide(false);
  }
</script>

<svelte:document onpointerdown={outside} />
<svelte:window onscrollcapture={onscroll} onresize={() => hide(false)} />

<button
  bind:this={btn}
  type="button"
  class="dd {cls}"
  {id}
  role="combobox"
  aria-haspopup="listbox"
  aria-controls="{id}-menu"
  aria-expanded={open}
  aria-disabled={disabled || undefined}
  aria-activedescendant={open ? `${id}-opt-${active}` : undefined}
  onclick={() => (open ? hide() : void show(idx))}
  {onkeydown}><span class="dd__value" lang={menuLabel == null ? cur[2] : undefined}>{menuLabel ?? cur[1]}</span><Icon id="chevron-down" cls="dd__chev" /></button
>
{#if POPOVER || open}
  <div class="dd-menu" id="{id}-menu" role="listbox" popover="manual" aria-labelledby="{id}-label" bind:this={menu}>
    {#each options as o, i (o[0])}
      <!-- keys are handled on the combobox button; options are picked by pointer here -->
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        class="dd-menu__opt"
        class:is-active={i === active}
        role="option"
        id="{id}-opt-{i}"
        aria-selected={menuLabel == null && o[0] === value}
        tabindex="-1"
        onclick={() => {
          set(i);
          hide();
        }}
        onpointermove={() => (active = i)}
        onpointerdown={(ev) => ev.preventDefault()}
      >
        <span class="dd-menu__label" lang={o[2]}>{o[1]}</span>{#if menuLabel == null && o[0] === value}<Icon id="check" cls="dd-menu__check" />{/if}
      </div>
    {/each}
  </div>
{/if}
