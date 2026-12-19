<script lang="ts">
  // Native modal <dialog> opened with showModal(): focus containment, inert background, Esc and the
  // back gesture come from the platform; the caller's state decides when it closes (onclose). The
  // element stays mounted, so closing transitions out (overlay/display allow-discrete in the CSS).
  // Light dismiss (closedby="any") only where nothing typed would be lost.
  // `class` is a template literal on purpose: a class set from a bare value pulls clsx into the bundle.
  import type { Snippet } from 'svelte';

  let {
    open,
    cls = 'dialog',
    labelledby,
    label,
    dismissable = true,
    onclose,
    onopen,
    children,
  }: {
    open: boolean;
    cls?: string;
    labelledby?: string;
    label?: string;
    dismissable?: boolean;
    onclose: () => void;
    onopen?: (d: HTMLDialogElement) => void;
    children: Snippet;
  } = $props();

  let d: HTMLDialogElement;
  let opener: HTMLElement | null = null;
  const CLOSEDBY = typeof HTMLDialogElement !== 'undefined' && 'closedBy' in HTMLDialogElement.prototype;
  let downOnBackdrop = false;

  function restoreFocus(ours?: boolean): void {
    const target = opener;
    opener = null;
    if (!target) return;
    const was = document.activeElement;
    const ok = ours ?? (!was || was === document.body || d.contains(was));
    if (ok && target.isConnected && !target.closest('[inert]')) target.focus();
  }

  $effect(() => {
    if (open && !d.open) {
      opener = document.activeElement as HTMLElement | null;
      try {
        d.showModal();
      } catch {
        d.setAttribute('open', '');
      }
      onopen?.(d);
    } else if (!open && d.open) {
      // The focus goes back to what opened the dialog only if it is still in the dialog (or nowhere). What the
      // dialog ran may have put it somewhere on purpose (Cancel of a control it armed): that is not taken away.
      const was = document.activeElement;
      const ours = !was || was === document.body || d.contains(was);
      d.close();
      restoreFocus(ours);
    }
  });

  function outside(ev: MouseEvent): boolean {
    if (ev.target !== d) return false;
    const r = d.getBoundingClientRect();
    return ev.clientX < r.left || ev.clientX > r.right || ev.clientY < r.top || ev.clientY > r.bottom;
  }
</script>

<dialog
  bind:this={d}
  class={`${cls}`}
  closedby={dismissable ? 'any' : 'closerequest'}
  aria-labelledby={labelledby}
  aria-label={label}
  oncancel={(ev) => {
    // Esc, the back gesture and closedby light dismiss: the state, not the platform, closes the dialog.
    if (ev.cancelable) ev.preventDefault();
    onclose();
  }}
  onclose={() => {
    if (open) onclose();
    restoreFocus();
  }}
  onpointerdown={(ev) => (downOnBackdrop = !CLOSEDBY && outside(ev))}
  onclick={(ev) => {
    if (downOnBackdrop && outside(ev) && dismissable) onclose();
    downOnBackdrop = false;
  }}
>
  {@render children()}
</dialog>
