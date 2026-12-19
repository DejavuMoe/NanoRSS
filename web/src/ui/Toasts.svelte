<script lang="ts">
  // Toasts live in a named region (a manual popover, so it shows above an open modal). Each has a close
  // button; its timer pauses while the pointer or focus is inside. Text is announced by the live region.
  import { tr } from '../lib/i18n.svelte';
  import { dropToast, POPOVER, removeToast, settle, toasts, topLayer } from '../lib/ui.svelte';
  import Icon from './Icon.svelte';

  let box = $state<HTMLDivElement>();

  // The toasts sit under the column the newest one came from (the list, the article, a dialog), so they never
  // straddle the line between two panes. Set through the CSSOM: CSP allows no style attributes.
  $effect(() => {
    const live = toasts.filter((t) => !t.leaving);
    const from = live[live.length - 1]?.from;
    if (!box || !live.length) return;
    if (!from) {
      box.style.removeProperty('--toast-x');
      box.style.removeProperty('--toast-max');
      return;
    }
    // the toast stays whole on screen even when its column is narrow
    const vw = document.documentElement.clientWidth;
    const max = Math.min(Math.max(from.width - 32, 240), vw - 32);
    const x = Math.min(Math.max(from.left + from.width / 2, 16 + max / 2), vw - 16 - max / 2);
    box.style.setProperty('--toast-x', `${x}px`);
    box.style.setProperty('--toast-max', `${max}px`);
  });
  $effect(() => {
    if (!box) return;
    if (toasts.length) {
      // re-show so the region is above a dialog opened after it
      topLayer(box, false);
      topLayer(box, true);
    } else topLayer(box, false);
  });

  function timer(node: HTMLElement, id: number): { destroy: () => void } {
    let left = 5000;
    let start = 0;
    let t = 0;
    // held by the pointer and the focus at once counts once: the time it had left is taken off once
    let paused = false;
    const arm = (): void => {
      clearTimeout(t);
      paused = false;
      start = Date.now();
      t = window.setTimeout(() => {
        if (!node.contains(document.activeElement)) dropToast(id);
      }, Math.max(left, 1500));
    };
    const hold = (): void => {
      if (paused) return;
      paused = true;
      clearTimeout(t);
      left -= Date.now() - start;
    };
    const leave = (): void => {
      if (paused && !node.contains(document.activeElement)) arm();
    };
    const pointerHold = (ev: PointerEvent): void => {
      if (ev.pointerType !== 'touch') hold();
    };
    const pointerLeave = (ev: PointerEvent): void => {
      if (ev.pointerType !== 'touch') leave();
    };
    const blur = (ev: FocusEvent): void => {
      if (paused && !node.contains(ev.relatedTarget as Node) && !node.matches(':hover')) arm();
    };
    node.addEventListener('pointerenter', pointerHold);
    node.addEventListener('pointerleave', pointerLeave);
    node.addEventListener('focusin', hold);
    node.addEventListener('focusout', blur);
    arm();
    return {
      destroy: () => {
        clearTimeout(t);
        node.removeEventListener('pointerenter', pointerHold);
        node.removeEventListener('pointerleave', pointerLeave);
        node.removeEventListener('focusin', hold);
        node.removeEventListener('focusout', blur);
      },
    };
  }
  // a leaving toast is removed once its exit transition has settled
  const settling = new Set<number>();
  $effect(() => {
    if (!toasts.length) {
      settling.clear();
      return;
    }
    for (const t of toasts) {
      if (!t.leaving || settling.has(t.id)) continue;
      settling.add(t.id);
      const n = box?.querySelector(`[data-toast="${t.id}"]`);
      requestAnimationFrame(() => {
        if (n)
          settle(n, () => {
            settling.delete(t.id);
            removeToast(t.id);
          });
        else {
          settling.delete(t.id);
          removeToast(t.id);
        }
      });
    }
  });
</script>

<div class="toasts" id="toasts" role="region" aria-label={tr('通知')} popover={POPOVER ? 'manual' : undefined} bind:this={box}>
  {#each toasts as t (t.id)}
    <div class="toast" class:is-leaving={t.leaving} data-toast={t.id} use:timer={t.id}>
      <span class="toast__text">{t.text}</span>
      {#if t.action}
        <button
          type="button"
          class="act"
          onclick={() => {
            t.action?.run();
            dropToast(t.id);
          }}>{t.action.label}</button
        >
      {/if}
      <button type="button" class="iconbtn toast__close" aria-label={tr('关闭通知')} onclick={() => dropToast(t.id)}><Icon id="x" /></button>
    </div>
  {/each}
</div>
