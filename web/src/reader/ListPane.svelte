<script lang="ts">
  // The article list of the current scope. A fixed view (Unread, All, Starred) has a short name, so title and
  // tools share one row. A feed or a folder has a name of any length: the name gets the first row to itself
  // (one line, ellipsis, full name on hover) and the tools take a second row, next to the feed's status.
  // Then skeleton / error / empty states or the day-grouped entries, and an end that loads the next page.
  import type { EntrySummary, View } from '../lib/api/types';
  import { errorText } from '../lib/errors';
  import { dayLabel, iso, listTime, num } from '../lib/format';
  import { tr } from '../lib/i18n.svelte';
  import { data } from '../lib/stores/data.svelte';
  import { entries, type Scope } from '../lib/stores/entries.svelte';
  import { shell } from '../lib/stores/shell.svelte';
  import { announce, flashes, toast } from '../lib/ui.svelte';
  import Confirm from '../ui/Confirm.svelte';
  import Icon from '../ui/Icon.svelte';
  import IconButton from '../ui/IconButton.svelte';
  import Notice from '../ui/Notice.svelte';
  import Status from '../ui/Status.svelte';

  let {
    scope,
    title,
    count,
    entryId,
    navOpen,
    reloading,
    marking,
    menuBtn = $bindable(),
    onmenu,
    onreload,
    onmarkall,
    setView,
    entryHref,
  }: {
    scope: Scope;
    title: string;
    count: number;
    entryId: number | null;
    navOpen: boolean;
    reloading: boolean;
    /** "Mark all read" is running. */
    marking: boolean;
    menuBtn?: HTMLButtonElement;
    onmenu: () => void;
    /** Reload the list; in a feed, fetch the feed first (`resume`: a paused feed is resumed). */
    onreload: (resume?: boolean) => void;
    onmarkall: () => unknown;
    setView: (v: View) => void;
    entryHref: (id: number) => string;
  } = $props();

  let header = $state<HTMLElement>();
  let pane = $state<HTMLElement>();
  let end = $state<HTMLElement>();
  let endSeen = $state(false);
  const feed = $derived(scope.feedId != null ? data.feedById.get(scope.feedId) : undefined);
  const stack = $derived(scope.feedId != null || scope.folderId != null);

  // the day labels stick under the list header, whatever height the header has
  $effect(() => {
    if (!header || !pane) return;
    const p = pane;
    const ro = new ResizeObserver(([e]) => p.style.setProperty('--listbar-h', `${e!.borderBoxSize[0]!.blockSize}px`));
    ro.observe(header);
    return () => ro.disconnect();
  });

  // The end of the list loads the next page by itself once it has stayed in view for a moment (scrolling past
  // it does nothing). It is a box of fixed height that is never the scroll anchor, so rows on screen do not move.
  const DWELL = 600;
  $effect(() => {
    if (!end) return;
    const io = new IntersectionObserver(([e]) => (endSeen = !!e?.isIntersecting));
    io.observe(end);
    return () => {
      io.disconnect();
      endSeen = false;
    };
  });
  $effect(() => {
    if (!endSeen || !entries.next || entries.list.is !== 'ready') return;
    const t = setTimeout(() => void entries.more(), DWELL);
    return () => clearTimeout(t);
  });

  async function quick(e: EntrySummary, star: boolean): Promise<void> {
    try {
      if (star) {
        await entries.setStarred(e.id, !e.starred);
        announce(e.starred ? tr('已加星标') : tr('已取消星标'));
      } else {
        await entries.setRead(e.id, !e.read);
        announce(e.read ? tr('已标为已读') : tr('已标为未读'));
      }
    } catch (err) {
      toast(errorText(err));
    }
  }
  const subject = (e: EntrySummary): string => e.title || tr('无标题');
  const SK = [0, 1, 2, 3, 4, 5, 6];
</script>

{#snippet tools()}
  <div class="listbar__tools">
    {#if scope.view !== 'starred'}
      <div class="seg" role="group" aria-label={tr('显示')}>
        {#each [['unread', '未读'], ['all', '全部']] as const as [v, label] (v)}
          <button type="button" class="seg__item" aria-pressed={scope.view === v} onclick={() => setView(v)}>{tr(label)}</button>
        {/each}
      </div>
    {/if}
    {#if !feed}
      <IconButton icon="refresh" label={tr('刷新列表')} key="r" busy={reloading} onclick={() => onreload()} />
    {:else if feed.enabled}
      <!-- one refresh in a feed: fetch it now, then reload the list -->
      <IconButton icon="refresh" label={tr('立即抓取并刷新')} key="r" busy={reloading} onclick={() => onreload()} />
    {:else}
      <IconButton icon="play" label={tr('恢复抓取')} busy={reloading} onclick={() => onreload(true)} />
    {/if}
    {#if scope.view !== 'starred'}
      <Confirm
        key="markall"
        cls="iconbtn"
        name={tr('全部标为已读')}
        tipKey="Shift+A"
        disabled={!count}
        confirm={tr('将 {n} 篇标为已读', { n: num(count) })}
        safe
        running={marking}
        run={onmarkall}><Icon id="check-all" /></Confirm
      >
    {/if}
  </div>
{/snippet}

<section class="pane pane--list" aria-label={tr('文章列表')} bind:this={pane}>
  <header class="listbar" class:listbar--stack={stack} bind:this={header}>
    <div class="listbar__row">
      <IconButton
        icon="menu"
        label={tr('打开导航')}
        cls="menu-btn"
        aria-controls="nav-pane"
        aria-expanded={navOpen}
        bind:el={menuBtn}
        onclick={onmenu}
      />
      <div class="listbar__title">
        <h1 dir="auto">{title}</h1>
        {#if scope.view !== 'starred' && count}
          <span class="listbar__count"><span class="sr">{tr('，')}</span>{num(count)}<span class="sr">{tr(' 篇未读')}</span></span>
        {/if}
      </div>
      {#if feed}
        <a class="iconbtn" href="/settings/feeds?edit={feed.id}" aria-label={tr('编辑订阅')} data-tip={tr('编辑订阅')}><Icon id="edit" /></a>
      {/if}
      {#if !stack}{@render tools()}{/if}
    </div>
    {#if stack}
      <div class="listbar__row listbar__row--tools">
        <div class="listbar__status">
          {#if feed}
            {#if flashes[`f${feed.id}`]}
              <span class="status status--ok"><span class="status__dot" aria-hidden="true"></span>{flashes[`f${feed.id}`]}</span>
            {:else}<Status {feed} />{/if}
          {/if}
        </div>
        {@render tools()}
      </div>
    {/if}
  </header>

  {#if entries.list.is === 'failed'}
    <div class="listerror">
      <Notice kind="danger" role="alert" title={tr('无法加载文章列表')} body={errorText(entries.list.error)} />
      <!-- the list is what failed: load it again, without fetching the feed first -->
      <button type="button" class="btn btn--sm" onclick={() => entries.load(scope)}><Icon id="refresh" /><span class="btn__label">{tr('重试')}</span></button>
    </div>
  {:else if entries.list.is === 'loading'}
    <p class="sr" role="status">{tr('加载中…')}</p>
    <div class="skeletons" aria-hidden="true">
      {#each SK as i (i)}
        <div class="skeleton-row"><span class="skeleton"></span><span class="skeleton skeleton--title"></span><span class="skeleton"></span></div>
      {/each}
    </div>
  {:else if !data.feeds.length}
    <div class="empty">
      <Icon id="rss" cls="empty__icon" />
      <h2 class="empty__title">{tr('还没有订阅')}</h2>
      <p class="empty__body">{tr('添加 Feed 地址、网站首页或 GitHub 仓库，也可以从其他阅读器导入 OPML。')}</p>
      <div class="empty__actions">
        <button type="button" class="btn btn--primary" onclick={() => shell.open('add')}
          ><Icon id="plus" /><span class="btn__label">{tr('添加订阅')}</span></button
        >
        <a class="btn" href="/settings/opml">{tr('导入 OPML')}</a>
      </div>
    </div>
  {:else if !entries.items.length}
    {@const unread = scope.view === 'unread'}
    <div class="empty">
      <Icon id={unread ? 'check-circle' : 'inbox'} cls="empty__icon" />
      <h2 class="empty__title">{unread ? tr('没有未读文章') : tr('没有文章')}</h2>
      {#if unread}
        <p class="empty__body">{tr('新文章抓取后会出现在这里。')}</p>
        <div class="empty__actions"><button type="button" class="btn" onclick={() => setView('all')}>{tr('查看全部文章')}</button></div>
      {/if}
    </div>
  {:else}
    <ol class="entries" aria-label={tr('文章')}>
      {#each entries.items as e, i (e.id)}
        {@const day = dayLabel(e.sort_at)}
        {#if i === 0 || day !== dayLabel(entries.items[i - 1]!.sort_at)}<li class="daygroup" aria-hidden="true">{day}</li>{/if}
        {@const f = data.feedById.get(e.feed_id)}
        <li class="entry" class:is-read={e.read} class:is-selected={entryId === e.id || entries.selectedId === e.id} id="entry-{e.id}">
          <a class="entry__link" href={entryHref(e.id)} aria-current={entryId === e.id || undefined}>
            <span class="entry__dot" aria-hidden="true"></span>
            <span class="entry__top"
              ><span class="entry__feed" dir="auto">{f?.title ?? ''}</span><Icon id="star" cls="entry__star{e.starred ? '' : ' is-off'}" />{#if e.starred}<span
                  class="sr">{tr('已加星标')}</span
                >{/if}<time class="entry__time" datetime={iso(e.sort_at)}>{listTime(e.sort_at)}</time></span
            >
            <span class="entry__title" dir="auto"
              >{#if !e.read}<span class="sr">{tr('未读：')}</span>{/if}{#if e.title}{e.title}{:else}<span class="entry__untitled">{tr('（无标题）')}</span
                >{/if}</span
            >
            {#if e.summary_text}<span class="entry__summary" dir="auto">{e.summary_text}</span>{/if}
          </a>
          <span class="entry__quick">
            <IconButton
              icon="star"
              label={tr('星标：{title}', { title: subject(e) })}
              cls={e.starred ? 'is-on' : ''}
              aria-pressed={e.starred}
              onclick={() => quick(e, true)}
            />
            <IconButton
              icon={e.read ? 'unread' : 'check'}
              label={tr(e.read ? '标为未读：{title}' : '标为已读：{title}', { title: subject(e) })}
              onclick={() => quick(e, false)}
            />
          </span>
        </li>
      {/each}
    </ol>
    <div class="listend" bind:this={end}>
      {#if entries.list.is === 'more-failed'}
        <p class="listend__error" role="alert"><Icon id="alert" /><span>{tr('无法加载更早的文章')}</span></p>
        <button type="button" class="act" onclick={() => entries.more()}>{tr('重试')}</button>
      {:else if entries.list.is === 'more'}
        <p role="status"><span class="spinner" aria-hidden="true"></span>{tr('正在加载更早的文章…')}</p>
      {:else if entries.next}
        <button type="button" class="act" onclick={() => entries.more()}>{tr('加载更多')}</button>
      {:else}
        <p>{tr('没有更早的文章')}</p>
      {/if}
    </div>
  {/if}
</section>

