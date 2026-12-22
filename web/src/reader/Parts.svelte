<script lang="ts">
  // A translated body in parts: what is done, and the original of what is not, with a quiet line where one turns
  // into the other. Watches the reading to ask for the next part before the reader gets there (model/ahead.ts).
  import { tick, untrack } from 'svelte';
  import type { Translation } from '../lib/api/types';
  import { ApiError } from '../lib/api/client';
  import { errorLead } from '../lib/errors';
  import { num } from '../lib/format';
  import { tr } from '../lib/i18n.svelte';
  import { newPace, scrolled, type Geometry } from '../lib/model/ahead.ts';
  import { entries } from '../lib/stores/entries.svelte';
  import Icon from '../ui/Icon.svelte';

  let { translation }: { translation: Translation } = $props();

  let box = $state<HTMLElement>();
  const now = $derived(entries.parts);
  const left = $derived(translation.parts.filter((p) => !p.translated));
  const chars = $derived(left.reduce((n, p) => n + p.chars, 0));

  const scroller = (): HTMLElement | null => box?.closest<HTMLElement>('.pane__scroll') ?? null;
  const pieces = (): HTMLElement[] => Array.from(box?.querySelectorAll<HTMLElement>(':scope > .part') ?? []);

  /* what to translate next: looked at when the scrolling settles and after every answer */
  let pace = newPace(0, 0);
  function geometry(s: HTMLElement): Geometry {
    const { top } = s.getBoundingClientRect();
    const parts = pieces().map((el) => {
      const r = el.getBoundingClientRect();
      return { top: r.top - top, bottom: r.bottom - top };
    });
    return { parts, height: s.clientHeight };
  }
  function look(): void {
    const s = scroller();
    const next = s && entries.partToAsk(geometry(s), pace, performance.now(), document.hidden);
    if (next) void entries.translatePart(next);
  }
  $effect(() => {
    void [now.busy, now.all, now.stopped, now.lead, Object.keys(now.failed).length, entries.tr.is, left.length];
    // after what is read was put back in its place (below)
    void tick().then(look);
  });
  $effect(() => {
    const s = scroller();
    if (!s) return;
    pace = newPace(s.scrollTop, performance.now());
    let settled: ReturnType<typeof setTimeout> | undefined;
    const later = (): void => {
      clearTimeout(settled);
      settled = setTimeout(look, 200);
    };
    const onscroll = (): void => {
      pace = scrolled(pace, s.scrollTop, performance.now(), s.clientHeight);
      later();
    };
    s.addEventListener('scroll', onscroll, { passive: true });
    window.addEventListener('resize', later);
    document.addEventListener('visibilitychange', later);
    return () => {
      clearTimeout(settled);
      s.removeEventListener('scroll', onscroll);
      window.removeEventListener('resize', later);
      document.removeEventListener('visibilitychange', later);
    };
  });

  /* What is being read stays where it is while the parts and lines around it change height: the part at the top of
     the window keeps its top edge. Done here, not by the browser's scroll anchoring (Safari has none), which is off
     meanwhile so that the two do not add up. */
  $effect.pre(() => {
    void [translation.parts.map((p) => p.translated), now.busy, now.all, now.stopped, now.wait, Object.keys(now.failed)];
    untrack(() => {
      const s = scroller();
      if (!s) return;
      const edge = s.getBoundingClientRect().top;
      const kept = pieces().filter((el) => el.getBoundingClientRect().top <= edge).pop();
      if (!kept) return;
      const before = kept.getBoundingClientRect().top;
      s.style.overflowAnchor = 'none';
      void tick().then(() => {
        const moved = kept.isConnected ? kept.getBoundingClientRect().top - before : 0;
        if (moved) s.scrollTop += moved;
        // not something the reader did
        pace = { ...pace, top: s.scrollTop };
        requestAnimationFrame(() => (s.style.overflowAnchor = ''));
      });
    });
  });
</script>

{#snippet line(i: number, edge: boolean)}
  {@const error = now.failed[i] ?? (now.stopped?.idx === i ? now.stopped.error : null)}
  {@const busy = now.busy === i}
  <div class="gap" class:gap--failed={!!error}>
    <span class="gap__text">
      {#if error}<Icon id="alert" /><span>{tr('这一部分没有译好：{reason}', { reason: errorLead(error) })}</span>
      {:else if busy && now.wait != null}<span>{tr('翻译服务的请求太频繁，{n} 秒后重试', { n: now.wait })}</span>
      {:else if busy}<span class="spinner" aria-hidden="true"></span><span
          >{now.all ? tr('正在翻译剩余部分') : tr('正在翻译这一部分…')}</span
        >
      {:else}<span>{now.all || now.stopped ? tr('以下为原文') : tr('以下为原文，读到这里之前会译好')}</span>{/if}
    </span>
    {#if error && !(error instanceof ApiError && error.code === 'translation_too_long')}
      <button type="button" class="gap__btn" onclick={() => void entries.retryPart(i)}>{tr('重试')}</button>
    {:else if busy && now.wait != null}
      <button type="button" class="gap__btn" onclick={() => void entries.retryPart(i)}>{tr('现在重试')}</button>
    {/if}
    {#if now.all ? busy : edge && left.length > 1}
      <button type="button" class="gap__btn" onclick={() => entries.translateRest(!now.all)}
        >{now.all ? tr('暂停') : tr('翻译剩余部分（约 {n} 字）', { n: num(chars) })}</button
      >
    {/if}
  </div>
{/snippet}

<div class="parts" bind:this={box}>
  {#each translation.parts as part, i (i)}
    {@const edge = !part.translated && (i === 0 || translation.parts[i - 1]!.translated)}
    {#if !part.translated && (edge || now.busy === i || i in now.failed || now.stopped?.idx === i)}{@render line(i, edge)}{/if}
    <!-- the translation was sanitised by the server after the service answered, the original before storage -->
    <div class="part" dir="auto" lang={part.translated ? translation.target : undefined}>{@html part.html}</div>
  {/each}
</div>
