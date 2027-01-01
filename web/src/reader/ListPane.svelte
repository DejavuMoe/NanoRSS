<script lang="ts">
  // The article list of the current scope. The bar is one row, as tall as the article's bar. A fixed view (Unread,
  // All, Starred) has a short name, so title and tools share it. A feed or a folder has a name of any length, which
  // never shares a row with buttons: it opens the list instead, with the feed's status under it.
  // Then skeleton / error / empty states or the day-grouped entries, and an end that loads the next page.
  import { sessionEpoch } from '../lib/api/client';
  import type { EntrySummary, View } from '../lib/api/types';
  import { errorDetail, errorText } from '../lib/errors';
  import { badge, dayLabel, iso, listTime, num } from '../lib/format';
  import { activeEntryId } from '../lib/model/entries.ts';
  import { repeatsTitle } from '../lib/model/text.ts';
  import { feedStatus, STATUS_CLASS } from './status';
  import { tr } from '../lib/i18n.svelte';
  import { data } from '../lib/stores/data.svelte';
  import { entries, type Scope } from '../lib/stores/entries.svelte';
  import { shell } from '../lib/stores/shell.svelte';
  import { announce, flashes, toast } from '../lib/ui.svelte';
  import Confirm from '../ui/Confirm.svelte';
  import Icon from '../ui/Icon.svelte';
  import IconButton from '../ui/IconButton.svelte';
  import Failure from '../ui/Failure.svelte';

  let {
    scope,
    title,
    count,
    entryId,
    navOpen,
    reloading,
    marking,
    canMark,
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
    /** The list "mark all read" counts from is on screen (not loading, not failed). */
    canMark: boolean;
    menuBtn?: HTMLButtonElement;
    onmenu: () => void;
    /** Reload the list; in a feed, fetch the feed first (`resume`: a paused feed is resumed). */
    onreload: (resume?: boolean) => void;
    onmarkall: () => unknown;
    setView: (v: View) => void;
    entryHref: (id: number) => string;
  } = $props();

  let end = $state<HTMLElement>();
  let endSeen = $state(false);
  const feed = $derived(scope.feedId != null ? data.feedById.get(scope.feedId) : undefined);
  const stack = $derived(scope.feedId != null || scope.folderId != null);
  const activeId = $derived(activeEntryId(entries.selectedId, entryId));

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
    const epoch = sessionEpoch;
    try {
      if (star) {
        await entries.setStarred(e.id, !e.starred);
        announce(e.starred ? tr('已加星标') : tr('已取消星标'));
      } else {
        await entries.setRead(e.id, !e.read);
        announce(e.read ? tr('已标为已读') : tr('已标为未读'));
      }
    } catch (err) {
      if (epoch === sessionEpoch) toast(errorText(err));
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
        disabled={!count || !canMark}
        confirm={tr('将 {n} 篇标为已读', { n: num(count) })}
        safe
        running={marking}
        run={onmarkall}><Icon id="check-all" /></Confirm
      >
    {/if}
  </div>
{/snippet}

{#snippet counted()}
  <!-- in Unread the number can only mean unread; elsewhere it says so -->
  {#if scope.view !== 'starred' && count}
    <span class="listbar__count"
      >{#if scope.view === 'unread'}<span class="sr">{tr('，')}</span>{badge(count)}<span class="sr">{tr(' 篇未读')}</span
        >{:else}{tr('{n} 未读', { n: badge(count) })}{/if}</span
    >
  {/if}
{/snippet}

<!-- The bar is outside the scroller: the list scrolls under it and the day labels stick to the scroller's top. It is
     one row as tall as the article's bar. A fixed view has a short name that shares the row with the tools; a feed or
     a folder has a name of any length, which opens the list below the bar instead. -->
<section class="pane pane--list" aria-label={tr('文章列表')}>
  <header class="listbar">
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
        {#if !stack}<h1 dir="auto">{title}</h1>{@render counted()}{/if}
      </div>
      {#if feed}
        <a class="iconbtn" href="/settings/feeds?edit={feed.id}" aria-label={tr('编辑订阅')} data-tip={tr('编辑订阅')}><Icon id="edit" /></a>
      {/if}
      {#if data.feeds.length}{@render tools()}{/if}
    </div>
  </header>

  <div class="pane__scroll">
  {#if stack}
    <div class="listhead">
      <h1 class="listhead__title" dir="auto">{title}{@render counted()}</h1>
      {#if feed}
        <!-- one line; a reason that does not fit is shown whole on hover, and in full when the list is empty -->
        <div class="listhead__status">
          {#if flashes[`f${feed.id}`]}
            <span class="status status--ok"><span class="status__dot" aria-hidden="true"></span>{flashes[`f${feed.id}`]}</span>
          {:else}
            {const status = $derived(feedStatus(feed))}
            <span class="status {STATUS_CLASS[status.kind]}"><span class="status__dot" aria-hidden="true"></span><span class="status__text">{status.text}</span></span>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
  {#if entries.list.is === 'failed'}
    <!-- the list is what failed: load it again, without fetching the feed first -->
    <Failure title={tr('无法加载文章列表')} body={errorText(entries.list.error)} retry={() => entries.load(scope)} />
  {:else if entries.list.is === 'loading'}
    <p class="sr" role="status">{tr('加载中…')}</p>
    <div class="skeletons" aria-hidden="true">
      <div class="skeleton-day"></div>
      {#each SK as i (i)}
        <div class="skeleton-row"><span class="skeleton"></span><span class="skeleton skeleton--title"></span><span class="skeleton"></span></div>
      {/each}
    </div>
  {:else if data.failure(['feeds']) != null}
    {const err = $derived(data.failure(['feeds']))}
    <Failure title={tr('无法读取订阅列表')} body={errorText(err)} detail={errorDetail(err)} retry={() => data.loadAll(['feeds', 'folders', 'counters'])} />
  {:else if !data.feeds.length}
    <div class="empty">
      <Icon id="rss" cls="empty__icon" />
      <h2 class="empty__title">{tr('还没有订阅')}</h2>
      <p class="empty__body">{tr('添加订阅地址、网站首页或 GitHub 仓库，也可以从其他阅读器导入 OPML。')}</p>
      <div class="empty__actions">
        <button type="button" class="btn btn--primary" onclick={() => shell.open('add')}
          ><Icon id="plus" /><span class="btn__label">{tr('添加订阅')}</span></button
        >
        <a class="btn" href="/settings/opml">{tr('导入 OPML')}</a>
      </div>
    </div>
  {:else if !entries.items.length}
    {const unread = $derived(scope.view === 'unread')}
    {const st = $derived(feed ? feedStatus(feed) : null)}
    {#if feed && st && (st.kind === 'error' || st.kind === 'paused')}
      <!-- an empty feed that cannot fetch: say why, and offer what fixes it -->
      <div class="empty">
        <Icon id={st.kind === 'error' ? 'alert' : 'pause'} cls="empty__icon" />
        <h2 class="empty__title">{st.kind === 'error' ? tr('这个订阅抓取出错') : tr('这个订阅已暂停')}</h2>
        <p class="empty__body empty__body--reason">{st.text}</p>
        <div class="empty__actions">
          {#if st.kind === 'error'}
            <button type="button" class="btn" aria-busy={reloading || undefined} onclick={() => onreload()}>{tr('立即抓取')}</button>
          {:else}
            <button type="button" class="btn" aria-busy={reloading || undefined} onclick={() => onreload(true)}>{tr('恢复抓取')}</button>
          {/if}
          <a class="btn" href="/settings/feeds?edit={feed.id}">{tr('编辑订阅')}</a>
        </div>
      </div>
    {:else if scope.view === 'starred'}
      <div class="empty">
        <Icon id="star" cls="empty__icon" />
        <h2 class="empty__title">{tr('还没有星标文章')}</h2>
        <p class="empty__body">{tr('在文章上点「星标」或按 s，文章就会留在这里。')}</p>
      </div>
    {:else if feed && st?.kind === 'pending'}
      <div class="empty">
        <Icon id="inbox" cls="empty__icon" />
        <h2 class="empty__title">{tr('等待首次抓取')}</h2>
        <p class="empty__body">{tr('第一次抓取完成后，文章会出现在这里。')}</p>
      </div>
    {:else}
      <div class="empty">
        <Icon id={unread ? 'check-circle' : 'inbox'} cls="empty__icon" />
        <h2 class="empty__title">{unread ? tr('没有未读文章') : tr('没有文章')}</h2>
        {#if unread}
          <p class="empty__body">{tr('新文章抓取后会出现在这里。')}</p>
          <div class="empty__actions"><button type="button" class="btn" onclick={() => setView('all')}>{tr('查看全部文章')}</button></div>
        {/if}
      </div>
    {/if}
  {:else}
    <ol class="entries" aria-label={tr('文章')}>
      {#each entries.items as e, i (e.id)}
        {const day = $derived(dayLabel(e.sort_at))}
        {#if i === 0 || day !== dayLabel(entries.items[i - 1]!.sort_at)}<li class="daygroup" aria-hidden="true">{day}</li>{/if}
        {const f = $derived(data.feedById.get(e.feed_id))}
        {const summary = $derived(e.summary_text && !repeatsTitle(e.title, e.summary_text) ? e.summary_text : '')}
        <!-- the kept translation's title, when the list is set to show it -->
        {const tt = $derived(data.settings?.translate_titles ? e.title_translated : undefined)}
        <li class={['entry', { 'is-read': e.read, 'is-selected': activeId === e.id }]} id="entry-{e.id}">
          <a class="entry__link" href={entryHref(e.id)} aria-current={entryId === e.id ? 'true' : undefined}>
            <span class="entry__dot" aria-hidden="true"></span>
            <span class="entry__top"
              ><span class="entry__feed" dir="auto">{f?.title ?? ''}</span>{#if tt}<Icon id="languages" cls="entry__tr" /><span class="sr">{tr('已翻译')}</span>{/if}<Icon id="star" cls="entry__star{e.starred ? '' : ' is-off'}" />{#if e.starred}<span
                  class="sr">{tr('已加星标')}</span
                >{/if}<time class="entry__time" datetime={iso(e.sort_at)}>{listTime(e.sort_at)}</time></span
            >
            <!-- title and summary share three lines, clamped as one block -->
            <span class="entry__text"
              ><span class="entry__title" dir="auto"
                >{#if !e.read}<span class="sr">{tr('未读：')}</span>{/if}{#if tt || e.title}{tt || e.title}{:else}<span class="entry__untitled">{tr('（无标题）')}</span
                  >{/if}</span
              >{#if summary}<span class="entry__summary" dir="auto">{summary}</span>{/if}</span
            >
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
  </div>
</section>
